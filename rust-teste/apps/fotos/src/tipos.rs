//! Tipos de Mídia do Fotos (só no desenho novo, Tahoe e Golden Gate), como "Tipos de Mídia" do Fotos do Mac.
//! Pelo nome do arquivo: Vídeos, Live Photos (foto com o .mov do mesmo nome), Capturas e Gravações de Tela e RAW.
//! Pelo EXIF, numa thread (fotos-tipos.txt guarda o resultado de cada foto): Selfies (lente da câmera frontal),
//! Retratos e Panoramas (CustomRendered do iPhone: 7, 8 e 9 retrato, 6 panorama; panorama também pela proporção) e
//! Animados (GIF/WebP com mais de um quadro). Só aparecem os tipos que têm fotos.

use std::collections::HashMap;

use super::*;
use comum::windows::Win32::System::Variant::{VT_LPSTR, VT_UI2};

pub const V_TIPOS: i32 = 9;
pub const WM_TIPOS: u32 = WM_APP + 10;
const SELFIE: u8 = 1;
const RETRATO: u8 = 2;
const PANORAMA: u8 = 4;
const ANIMADO: u8 = 8;
pub const NOMES: [&str; 9] = ["Vídeos", "Selfies", "Live Photos", "Retratos", "Panoramas", "Capturas de Tela", "Gravações de Tela", "Animados", "RAW"];

#[derive(Default)]
pub struct Tipos {
    /// caminho -> bits SELFIE/RETRATO/PANORAMA/ANIMADO
    pub bits: HashMap<String, u8>,
    pub pronto: bool,
    /// os tipos com fotos, na ordem de NOMES (índice do tipo)
    pub visiveis: Vec<usize>,
}

fn t() -> &'static mut Tipos {
    &mut a().tip
}

fn raw(x: &str) -> bool {
    matches!(x, "dng" | "cr2" | "cr3" | "nef" | "arw" | "raf" | "orf" | "rw2" | "pef" | "srw")
}
fn gravacao(i: &ItemF) -> bool {
    let n = i.path.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    i.video && (n.starts_with("rpreplay") || n.starts_with("screenrecording") || n.starts_with("screen recording") || n.starts_with("gravação de tela") || n.starts_with("gravacao de tela"))
}
/// A foto é do tipo k (índice em NOMES)?
pub fn tem(i: &ItemF, k: usize) -> bool {
    if i.lixo.is_some() {
        return false;
    }
    let b = || t().bits.get(&i.path).copied().unwrap_or(0);
    match k {
        0 => i.video,
        1 => !i.video && b() & SELFIE != 0,
        2 => i.live,
        3 => !i.video && b() & RETRATO != 0,
        4 => !i.video && b() & PANORAMA != 0,
        5 => i.shot,
        6 => gravacao(i),
        7 => !i.video && b() & ANIMADO != 0,
        _ => raw(&ext(&i.path)),
    }
}
pub fn itens(k: usize) -> Vec<usize> {
    let mut v: Vec<usize> = (0..a().all.len()).filter(|&i| tem(&a().all[i], k)).collect();
    v.sort_by_key(|&i| a().all[i].time);
    v
}
fn recalcular() {
    t().visiveis = (0..NOMES.len()).filter(|&k| (0..a().all.len()).any(|i| tem(&a().all[i], k))).collect();
}

unsafe fn texto(q: &IWICMetadataQueryReader, k: &str) -> Option<String> {
    let kw = wz(k);
    let mut v = PROPVARIANT::default();
    q.GetMetadataByName(pc(&kw), &mut v).ok()?;
    let raw = v.as_raw();
    if raw.Anonymous.Anonymous.vt != VT_LPSTR.0 {
        return None;
    }
    let p = raw.Anonymous.Anonymous.Anonymous.pszVal;
    if p.is_null() {
        return None;
    }
    Some(std::ffi::CStr::from_ptr(p as *const i8).to_string_lossy().into_owned())
}
unsafe fn curto(q: &IWICMetadataQueryReader, k: &str) -> Option<u16> {
    let kw = wz(k);
    let mut v = PROPVARIANT::default();
    q.GetMetadataByName(pc(&kw), &mut v).ok()?;
    let raw = v.as_raw();
    (raw.Anonymous.Anonymous.vt == VT_UI2.0).then(|| raw.Anonymous.Anonymous.Anonymous.uiVal)
}
/// Os bits de uma foto pelo WIC (sem decodificar os pixels)
fn ler(f: &IWICImagingFactory, p: &str) -> u8 {
    unsafe {
        let pw = wz(p);
        let Ok(dec) = f.CreateDecoderFromFilename(pc(&pw), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand) else { return 0 };
        let mut b = 0u8;
        if dec.GetFrameCount().unwrap_or(1) > 1 && matches!(ext(p).as_str(), "gif" | "webp") {
            b |= ANIMADO;
        }
        let Ok(fr) = dec.GetFrame(0) else { return b };
        let (mut w, mut h) = (0u32, 0u32);
        let _ = fr.GetSize(&mut w, &mut h);
        let (maior, menor) = (w.max(h) as f32, w.min(h).max(1) as f32);
        if maior / menor >= 2.2 && maior >= 2000.0 {
            b |= PANORAMA;
        }
        if let Ok(q) = fr.GetMetadataQueryReader() {
            for base in ["/app1/ifd/exif", "/ifd/exif"] {
                if let Some(cr) = curto(&q, &format!("{base}/{{ushort=41985}}")) {
                    match cr {
                        7..=9 => b |= RETRATO,
                        6 => b |= PANORAMA,
                        _ => {}
                    }
                }
                if let Some(l) = texto(&q, &format!("{base}/{{ushort=42036}}")) {
                    if l.to_lowercase().contains("front") {
                        b |= SELFIE;
                    }
                }
            }
        }
        b
    }
}

/// Depois da varredura: lê o EXIF das fotos novas numa thread
pub fn iniciar() {
    recalcular();
    let itens: Vec<(String, u64)> = a().all.iter().filter(|i| !i.video && !i.shot && i.lixo.is_none()).map(|i| (i.path.clone(), i.time)).collect();
    let h = wnd().0 as usize;
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let arq = data_path("fotos-tipos.txt");
        let mut cache: HashMap<String, (u64, u8)> = HashMap::new();
        for l in std::fs::read_to_string(&arq).unwrap_or_default().lines() {
            let v: Vec<&str> = l.splitn(3, '\t').collect();
            if v.len() == 3 {
                cache.insert(v[2].to_string(), (v[0].parse().unwrap_or(0), v[1].parse().unwrap_or(0)));
            }
        }
        let f: Option<IWICImagingFactory> = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok();
        let mut res = HashMap::new();
        let mut out = String::new();
        let mut novos = 0;
        for (p, tm) in itens {
            let b = match cache.get(&p) {
                Some((ct, b)) if *ct == tm => *b,
                _ => {
                    novos += 1;
                    f.as_ref().map_or(0, |f| ler(f, &p))
                }
            };
            out.push_str(&format!("{tm}\t{b}\t{p}\n"));
            if b != 0 {
                res.insert(p, b);
            }
        }
        if novos > 0 {
            let _ = std::fs::write(&arq, out);
        }
        let ptr = Box::into_raw(Box::new(res));
        if PostMessageW(HWND(h as *mut c_void), WM_TIPOS, WPARAM(0), LPARAM(ptr as isize)).is_err() {
            drop(Box::from_raw(ptr));
        }
    });
}
pub fn chegou(m: HashMap<String, u8>) {
    t().bits = m;
    t().pronto = true;
    recalcular();
    if a().view == V_TIPOS {
        if let Some(k) = a().col.sub.as_ref().and_then(|s| s.tipo) {
            let v = itens(k);
            if let Some(s) = &mut a().col.sub {
                s.itens = v;
            }
        }
        filter();
    }
}

/// Cartões dos tipos (como os álbuns); devolve a altura usada
pub fn layout_cartoes(x0: f32, wd: f32, y0: f32) -> f32 {
    let gap = 18.0;
    let cols = (((wd + gap) / (170.0 + gap)) as i32).max(1);
    let cw = ((wd - (cols - 1) as f32 * gap) / cols as f32).min(240.0);
    let ch = cw + 44.0;
    let tb = a().tb;
    let vis = t().visiveis.clone();
    for (n, &k) in vis.iter().enumerate() {
        let (col, row) = (n as i32 % cols, n as i32 / cols);
        let x = x0 + col as f32 * (cw + gap);
        let y = y0 + 8.0 + row as f32 * (ch + gap);
        let v = itens(k);
        a().cells.push(Cell { idx: k, r: rf(x, tb + y, x + cw, tb + y + ch), card: 6, year: 0, ym: 0, count: v.len(), capa: v.last().copied().unwrap_or(usize::MAX) });
    }
    let rows = (vis.len() as i32 + cols - 1) / cols;
    8.0 + rows as f32 * (ch + gap)
}
pub fn desenhar(c: &Cell, r: RectF, dark: bool, now: u64) {
    albuns::cartao(&tr(NOMES[c.idx]), c, r, dark, now);
}
pub fn abrir(k: usize) {
    a().col.sub = Some(colecoes::Sub { titulo: tr(NOMES[k]), itens: itens(k), geo: None, pos: None, pessoa: None, album: None, tipo: Some(k) });
    a().sel = -1;
    filter();
    a().scroll = scroll_start();
    invalidate();
}
