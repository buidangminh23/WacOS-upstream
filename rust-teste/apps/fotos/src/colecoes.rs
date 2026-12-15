//! Memórias e Lugares do Fotos (só no desenho novo, Tahoe e Golden Gate), como no Fotos do Mac.
//! Memórias: "Neste Dia" (fotos de dias como hoje em anos passados), os passeios (fotos tiradas perto umas das outras
//! no tempo, com o nome do lugar quando têm GPS) e "O Melhor de <ano>".
//! Lugares: as fotos com GPS num mapa (blocos do OpenStreetMap repintados com as cores do Apple Maps), juntas em
//! grupos com a quantidade; arrastar move, a roda aproxima, clicar num grupo mostra as fotos dele.
//! O GPS sai do EXIF pelo WIC numa thread e fica em fotos-gps.txt; os nomes dos lugares vêm do Nominatim (uma
//! consulta por segundo, guardados em fotos-lugares.txt); os blocos ficam em %LOCALAPPDATA%\WacOS\FotosMapa.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};

use super::*;
use comum::windows::Win32::System::Variant::{VT_LPSTR, VT_UI8, VT_VECTOR};

pub const WM_GPS: u32 = WM_APP + 5;
pub const WM_TILE: u32 = WM_APP + 6;
pub const WM_GEO: u32 = WM_APP + 7;
pub const V_MEMORIAS: i32 = 5;
pub const V_LUGARES: i32 = 6;
const AGENTE: &str = "WacOS-Photos/1.0 (+https://github.com/renzyxreal/WacOS)";
const HORA: u64 = 3600 * 10_000_000;

pub struct Memoria {
    pub titulo: String,
    pub sub: String,
    pub itens: Vec<usize>,
    pub capa: usize,
}

/// Uma memória ou um grupo do mapa aberto em grade
pub struct Sub {
    pub titulo: String,
    pub itens: Vec<usize>,
    pub geo: Option<String>,
    /// centro das fotos com GPS, para o botão "Abrir no Mapas"
    pub pos: Option<(f64, f64)>,
    /// centro dos rostos, quando é uma pessoa (para dar nome e achar a pessoa depois de reagrupar)
    pub pessoa: Option<Vec<f32>>,
    /// nome do álbum, quando é um álbum aberto
    pub album: Option<String>,
    /// índice em tipos::NOMES, quando é um Tipo de Mídia aberto
    pub tipo: Option<usize>,
}

type TileKey = (i32, i32, i32, bool);
type Fila<T> = Arc<(Mutex<VecDeque<T>>, Condvar)>;

#[derive(Default)]
pub struct Mapa {
    pub z: i32,
    pub cx: f64,
    pub cy: f64,
    pub pronto: bool,
    pub tiles: HashMap<TileKey, Thumb>,
    pub fila: Option<Fila<TileKey>>,
    /// (x, y do clique, cx, cy de então, mexeu)
    pub arrasto: Option<(f32, f32, f64, f64, bool)>,
    /// centro na tela, raio e itens (índices em `all`)
    pub grupos: Vec<(Ponto, f32, Vec<usize>)>,
}

#[derive(Default)]
pub struct Colecoes {
    pub gps: HashMap<String, (f64, f64)>,
    pub gps_pronto: bool,
    pub nomes: HashMap<String, String>,
    pub geo_fila: Option<Fila<(String, f64, f64)>>,
    pub pedidos: std::collections::HashSet<String>,
    pub memorias: Vec<Memoria>,
    pub sub: Option<Sub>,
    pub mapa: Mapa,
}

fn c() -> &'static mut Colecoes {
    &mut a().col
}

pub fn ativo() -> bool {
    bar() > 0.0 && (a().view == V_MEMORIAS || a().view == V_LUGARES || a().view == pessoas::V_PESSOAS || a().view == albuns::V_ALBUNS || a().view == tipos::V_TIPOS)
}
/// Memórias ou Lugares na tela principal (cartões ou mapa), e não a grade de uma memória
pub fn principal() -> bool {
    ativo() && c().sub.is_none()
}

fn chave_geo(lat: f64, lon: f64) -> String {
    format!("{lat:.2},{lon:.2}")
}

fn camera(i: &ItemF) -> bool {
    !i.shot && i.lixo.is_none() && ext(&i.path) != "png"
}

// ======================= GPS
unsafe fn graus(q: &IWICMetadataQueryReader, k: &str) -> Option<f64> {
    let kw = wz(k);
    let mut v = PROPVARIANT::default();
    q.GetMetadataByName(pc(&kw), &mut v).ok()?;
    let raw = v.as_raw();
    if raw.Anonymous.Anonymous.vt != (VT_VECTOR.0 | VT_UI8.0) {
        return None;
    }
    let ca = &raw.Anonymous.Anonymous.Anonymous.cauh;
    if ca.cElems < 3 || ca.pElems.is_null() {
        return None;
    }
    let s = std::slice::from_raw_parts(ca.pElems as *const u64, ca.cElems as usize);
    let r = |x: u64| {
        let (n, d) = ((x & 0xffff_ffff) as f64, (x >> 32) as f64);
        if d == 0.0 {
            0.0
        } else {
            n / d
        }
    };
    Some(r(s[0]) + r(s[1]) / 60.0 + r(s[2]) / 3600.0)
}
unsafe fn letra(q: &IWICMetadataQueryReader, k: &str) -> u8 {
    let kw = wz(k);
    let mut v = PROPVARIANT::default();
    if q.GetMetadataByName(pc(&kw), &mut v).is_err() {
        return 0;
    }
    let raw = v.as_raw();
    if raw.Anonymous.Anonymous.vt != VT_LPSTR.0 {
        return 0;
    }
    let p = raw.Anonymous.Anonymous.Anonymous.pszVal;
    if p.is_null() {
        0
    } else {
        *p
    }
}
pub fn ler_gps(f: &IWICImagingFactory, p: &str) -> Option<(f64, f64)> {
    unsafe {
        let pw = wz(p);
        let dec = f.CreateDecoderFromFilename(pc(&pw), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        let fr = dec.GetFrame(0).ok()?;
        let q = fr.GetMetadataQueryReader().ok()?;
        for base in ["/app1/ifd/gps", "/ifd/gps"] {
            let (Some(mut lat), Some(mut lon)) = (graus(&q, &format!("{base}/{{ushort=2}}")), graus(&q, &format!("{base}/{{ushort=4}}"))) else { continue };
            if letra(&q, &format!("{base}/{{ushort=1}}")) == b'S' {
                lat = -lat;
            }
            if letra(&q, &format!("{base}/{{ushort=3}}")) == b'W' {
                lon = -lon;
            }
            if lat == 0.0 && lon == 0.0 {
                return None;
            }
            return Some((lat, lon));
        }
        None
    }
}

/// Depois da varredura: o GPS de cada foto, do cache (mesmo caminho e mesma data) ou do EXIF
pub fn iniciar_gps() {
    let itens: Vec<(String, u64)> = a().all.iter().filter(|i| !i.video && i.lixo.is_none()).map(|i| (i.path.clone(), i.time)).collect();
    let h = wnd().0 as usize;
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let arq = data_path("fotos-gps.txt");
        let mut cache: HashMap<String, (u64, Option<(f64, f64)>)> = HashMap::new();
        for l in std::fs::read_to_string(&arq).unwrap_or_default().lines() {
            let v: Vec<&str> = l.splitn(4, '\t').collect();
            if v.len() == 4 {
                let t = v[0].parse().unwrap_or(0);
                let g = match (v[1].parse::<f64>(), v[2].parse::<f64>()) {
                    (Ok(la), Ok(lo)) => Some((la, lo)),
                    _ => None,
                };
                cache.insert(v[3].to_string(), (t, g));
            }
        }
        let f: Option<IWICImagingFactory> = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok();
        let mut res = HashMap::new();
        let mut out = String::new();
        let mut novos = 0;
        for (p, t) in itens {
            let g = match cache.get(&p) {
                Some((ct, g)) if *ct == t => *g,
                _ => {
                    novos += 1;
                    f.as_ref().and_then(|f| ler_gps(f, &p))
                }
            };
            match g {
                Some((la, lo)) => {
                    out.push_str(&format!("{t}\t{la:.6}\t{lo:.6}\t{p}\n"));
                    res.insert(p, (la, lo));
                }
                None => out.push_str(&format!("{t}\t-\t-\t{p}\n")),
            }
        }
        if novos > 0 {
            let _ = std::fs::write(&arq, out);
        }
        let ptr = Box::into_raw(Box::new(res));
        if PostMessageW(HWND(h as *mut c_void), WM_GPS, WPARAM(0), LPARAM(ptr as isize)).is_err() {
            drop(Box::from_raw(ptr));
        }
    });
}
pub fn gps_chegou(m: HashMap<String, (f64, f64)>) {
    c().gps = m;
    c().gps_pronto = true;
    c().mapa.pronto = false;
    filter();
}

// ======================= nomes dos lugares (Nominatim)
fn carregar_nomes() {
    if !c().nomes.is_empty() {
        return;
    }
    for l in std::fs::read_to_string(data_path("fotos-lugares.txt")).unwrap_or_default().lines() {
        if let Some((k, v)) = l.split_once('\t') {
            c().nomes.insert(k.to_string(), v.to_string());
        }
    }
    c().nomes.insert(String::new(), String::new());
}
/// Nome do lugar (cidade/província) já conhecido; se não, pede e devolve None
pub fn nome_lugar(lat: f64, lon: f64) -> Option<String> {
    carregar_nomes();
    let k = chave_geo(lat, lon);
    if let Some(n) = c().nomes.get(&k) {
        return (!n.is_empty()).then(|| n.clone());
    }
    if c().pedidos.insert(k.clone()) {
        let q = c()
            .geo_fila
            .get_or_insert_with(|| {
                let q: Fila<(String, f64, f64)> = Arc::new((Mutex::new(VecDeque::new()), Condvar::new()));
                let (q2, h) = (q.clone(), wnd().0 as usize);
                let lang = idioma::code().split(['-', '_']).next().unwrap_or("en").to_string();
                std::thread::spawn(move || geo_worker(q2, h, lang));
                q
            })
            .clone();
        q.0.lock().unwrap().push_back((k, lat, lon));
        q.1.notify_one();
    }
    None
}
fn geo_worker(q: Fila<(String, f64, f64)>, h: usize, lang: String) {
    loop {
        let (k, lat, lon) = {
            let (m, cv) = &*q;
            let mut g = m.lock().unwrap();
            while g.is_empty() {
                g = cv.wait(g).unwrap();
            }
            g.pop_front().unwrap()
        };
        let path = format!("/reverse?format=jsonv2&lat={lat:.4}&lon={lon:.4}&zoom=10&accept-language={lang}");
        let nome = comum::rede::get("nominatim.openstreetmap.org", &path, AGENTE, 200_000)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .map(|j| {
                ["city", "town", "village", "county", "state", "country"]
                    .iter()
                    .map(|c| comum::rede::json_field(&j, c))
                    .find(|s| !s.is_empty())
                    .unwrap_or_default()
            });
        let Some(nome) = nome else {
            std::thread::sleep(std::time::Duration::from_secs(2));
            continue;
        };
        let ptr = Box::into_raw(Box::new((k, nome)));
        unsafe {
            if PostMessageW(HWND(h as *mut c_void), WM_GEO, WPARAM(0), LPARAM(ptr as isize)).is_err() {
                drop(Box::from_raw(ptr));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(1100));
    }
}
pub fn geo_chegou(k: String, nome: String) {
    c().nomes.insert(k.clone(), nome.clone());
    let mut s = String::new();
    for (k, v) in &c().nomes {
        if !k.is_empty() {
            s.push_str(&format!("{k}\t{v}\n"));
        }
    }
    let _ = std::fs::write(data_path("fotos-lugares.txt"), s);
    if let Some(sub) = &mut c().sub {
        if sub.geo.as_deref() == Some(k.as_str()) && !nome.is_empty() {
            sub.titulo = nome;
        }
    }
    if a().view == V_MEMORIAS {
        montar_memorias();
    }
}

// ======================= Memórias
fn centro(itens: &[usize]) -> Option<(f64, f64)> {
    let pts: Vec<(f64, f64)> = itens.iter().filter_map(|&i| c().gps.get(&a().all[i].path).copied()).collect();
    if pts.is_empty() {
        return None;
    }
    let n = pts.len() as f64;
    Some((pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1).sum::<f64>() / n))
}
fn melhor(itens: &[usize]) -> usize {
    *itens.iter().max_by_key(|&&i| capa(&a().all[i])).unwrap_or(&0)
}
fn dia(t: u64) -> String {
    let st = st_local(t);
    format!("{} {}", st.wDay, idioma::month_name(st.wMonth as i32, false))
}
fn dia_ano(t: u64) -> String {
    format!("{} {}", dia(t), st_local(t).wYear)
}

pub fn montar_memorias() {
    let all = &a().all;
    let mut ord: Vec<usize> = (0..all.len()).filter(|&i| camera(&all[i])).collect();
    ord.sort_by_key(|&i| all[i].time);
    let mut mem = Vec::new();
    // Neste Dia: o mesmo dia (±1) de anos anteriores
    let hoje = st_local(ft_now());
    let doy = |st: &SYSTEMTIME| st.wMonth as i32 * 31 + st.wDay as i32;
    let neste: Vec<usize> = ord
        .iter()
        .copied()
        .filter(|&i| {
            let st = st_local(all[i].time);
            st.wYear < hoje.wYear && (doy(&st) - doy(&hoje)).abs() <= 1
        })
        .collect();
    if !neste.is_empty() {
        mem.push(Memoria { titulo: tr("Neste Dia"), sub: format!("{} {}", hoje.wDay, idioma::month_name(hoje.wMonth as i32, false)), capa: melhor(&neste), itens: neste });
    }
    // passeios: fotos com menos de 8 horas entre uma e outra
    let mut eventos: Vec<Vec<usize>> = Vec::new();
    for &i in &ord {
        match eventos.last_mut() {
            Some(e) if all[i].time.saturating_sub(all[*e.last().unwrap()].time) < 8 * HORA => e.push(i),
            _ => eventos.push(vec![i]),
        }
    }
    let mut ev: Vec<Memoria> = Vec::new();
    // como no Mac, o que vira memória são os passeios longe de casa (bastam 5 fotos); em casa ou sem GPS só os dias
    // com muitas fotos. "Casa" é a região (0,1°, uns 10 km) com mais fotos.
    let mut regioes: HashMap<(i32, i32), usize> = HashMap::new();
    for g in c().gps.values() {
        *regioes.entry(((g.0 * 10.0).round() as i32, (g.1 * 10.0).round() as i32)).or_default() += 1;
    }
    let casa = regioes.into_iter().max_by_key(|r| r.1).map(|r| (r.0 .0 as f64 / 10.0, r.0 .1 as f64 / 10.0));
    let longe = |p: (f64, f64)| casa.map_or(true, |h| (p.0 - h.0).hypot((p.1 - h.1) * (h.0.to_radians().cos())) > 0.3);
    for e in eventos.into_iter().filter(|e| if centro(e).is_some_and(longe) { e.len() >= 5 } else { e.len() >= 20 }) {
        let (t0, t1) = (all[e[0]].time, all[*e.last().unwrap()].time);
        let data = if st_local(t0).wDay == st_local(t1).wDay && t1 - t0 < 24 * HORA { dia_ano(t0) } else { format!("{} – {}", dia(t0), dia_ano(t1)) };
        let lugar = centro(&e).filter(|&p| longe(p)).and_then(|(la, lo)| nome_lugar(la, lo));
        let (titulo, sub) = match lugar {
            Some(l) => (l, data),
            None => (data, cf!(tr("%d Fotos"), e.len() as i32)),
        };
        ev.push(Memoria { titulo, sub, capa: melhor(&e), itens: e });
    }
    ev.reverse();
    mem.extend(ev);
    // O Melhor de <ano>, dos anos que já passaram
    let mut anos: Vec<i32> = ord.iter().map(|&i| st_local(all[i].time).wYear as i32).collect();
    anos.dedup();
    for y in anos.into_iter().rev().filter(|&y| y < hoje.wYear as i32) {
        let itens: Vec<usize> = ord.iter().copied().filter(|&i| st_local(all[i].time).wYear as i32 == y).collect();
        if itens.len() >= 12 {
            mem.push(Memoria { titulo: cf!(tr("O Melhor de %d"), y), sub: cf!(tr("%d Fotos"), itens.len() as i32), capa: melhor(&itens), itens });
        }
    }
    c().memorias = mem;
}

/// Itens que a grade mostra nas duas abas (memória/grupo aberto, ou o que está no mapa)
pub fn itens_visao() -> Vec<usize> {
    if let Some(s) = &c().sub {
        return s.itens.clone();
    }
    if a().view == V_MEMORIAS {
        montar_memorias();
        return Vec::new();
    }
    if a().view == pessoas::V_PESSOAS || a().view == albuns::V_ALBUNS || a().view == tipos::V_TIPOS {
        return Vec::new();
    }
    let mut v: Vec<usize> = (0..a().all.len()).filter(|&i| c().gps.contains_key(&a().all[i].path)).collect();
    v.sort_by_key(|&i| a().all[i].time);
    v
}

pub fn abrir_memoria(n: usize) {
    let Some(m) = c().memorias.get(n) else { return };
    let pos = centro(&m.itens);
    c().sub = Some(Sub { titulo: m.titulo.clone(), itens: m.itens.clone(), geo: None, pos, pessoa: None, album: None, tipo: None });
    a().sel = -1;
    filter();
    a().scroll = scroll_start();
    invalidate();
}
/// Abre as fotos de uma pessoa (índice na lista de Pessoas)
pub fn abrir_pessoa(k: usize) {
    let Some(pe) = a().pes.lista.get(k) else { return };
    let titulo = pe.nome.clone();
    c().sub = Some(Sub { titulo, itens: pe.itens.clone(), geo: None, pos: None, pessoa: Some(pe.centro.clone()), album: None, tipo: None });
    a().sel = -1;
    filter();
    a().scroll = scroll_start();
    invalidate();
}
/// Depois de reagrupar: a pessoa aberta pega as fotos e o nome de agora
pub fn atualizar_sub_pessoa() {
    let Some(s) = &mut c().sub else { return };
    let Some(centro) = &s.pessoa else { return };
    if let Some(k) = pessoas::achar(centro) {
        let pe = &a().pes.lista[k];
        s.itens = pe.itens.clone();
        s.titulo = pe.nome.clone();
        s.pessoa = Some(pe.centro.clone());
    }
}
pub fn voltar() -> bool {
    if c().sub.take().is_none() {
        return false;
    }
    a().sel = -1;
    filter();
    a().scroll = 0.0;
    invalidate();
    true
}

/// Cartões das memórias (dois por linha, como no Mac); devolve a altura usada
pub fn layout_memorias(x0: f32, wd: f32, y0: f32) -> f32 {
    let gap = 14.0;
    let cols = (((wd + gap) / (440.0 + gap)) as i32).max(1);
    let cw = (wd - (cols - 1) as f32 * gap) / cols as f32;
    let ch = cw * 0.62;
    let n = c().memorias.len();
    for k in 0..n {
        let (col, row) = (k as i32 % cols, k as i32 / cols);
        let x = x0 + col as f32 * (cw + gap);
        let y = y0 + row as f32 * (ch + gap);
        let tb = a().tb;
        a().cells.push(Cell { idx: k, r: rf(x, tb + y, x + cw, tb + y + ch), card: 3, year: 0, ym: 0, count: c().memorias[k].itens.len(), capa: c().memorias[k].capa });
    }
    let rows = (n as i32 + cols - 1) / cols;
    rows as f32 * (ch + gap)
}
pub fn texto_cartao(k: usize) -> (String, String) {
    c().memorias.get(k).map(|m| (m.titulo.clone(), m.sub.clone())).unwrap_or_default()
}

// ======================= mapa
fn mundo(lat: f64, lon: f64, z: i32) -> (f64, f64) {
    let n = 256.0 * 2f64.powi(z);
    let la = lat.clamp(-85.0, 85.0).to_radians();
    ((lon + 180.0) / 360.0 * n, (1.0 - (la.tan() + 1.0 / la.cos()).ln() / std::f64::consts::PI) / 2.0 * n)
}
fn area() -> RectF {
    let sz = size();
    rf(a().sb, a().tb, sz.width, sz.height)
}
fn enquadrar() {
    let pts: Vec<(f64, f64)> = c().gps.values().copied().collect();
    let r = area();
    let (w, h) = ((r.right - r.left) as f64 - 120.0, (r.bottom - r.top) as f64 - 120.0);
    let mp = &mut c().mapa;
    if pts.is_empty() {
        mp.z = 3;
        let (x, y) = mundo(16.0, 106.0, 3);
        (mp.cx, mp.cy) = (x, y);
    } else {
        let mut z = 16;
        while z > 2 {
            let xs: Vec<(f64, f64)> = pts.iter().map(|p| mundo(p.0, p.1, z)).collect();
            let (x0, x1) = xs.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
            let (y0, y1) = xs.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
            if x1 - x0 <= w && y1 - y0 <= h {
                break;
            }
            z -= 1;
        }
        mp.z = z;
        let xs: Vec<(f64, f64)> = pts.iter().map(|p| mundo(p.0, p.1, z)).collect();
        let (x0, x1) = xs.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
        let (y0, y1) = xs.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
        (mp.cx, mp.cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    }
    mp.pronto = true;
}
pub fn zoom_mapa(d: i32, em: Option<(f32, f32)>) {
    let r = area();
    let (mx, my) = em.unwrap_or(((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0));
    let mp = &mut c().mapa;
    let nz = (mp.z + d).clamp(2, 18);
    if nz == mp.z {
        return;
    }
    let (ox, oy) = ((mx - (r.left + r.right) / 2.0) as f64, (my - (r.top + r.bottom) / 2.0) as f64);
    let k = 2f64.powi(nz - mp.z);
    mp.cx = (mp.cx + ox) * k - ox;
    mp.cy = (mp.cy + oy) * k - oy;
    mp.z = nz;
    invalidate();
}

fn pasta_tiles() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_default();
    std::path::PathBuf::from(base).join("WacOS").join("FotosMapa")
}
fn tile_worker(q: Fila<TileKey>, h: usize) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    loop {
        let k = {
            let (m, cv) = &*q;
            let mut g = m.lock().unwrap();
            while g.is_empty() {
                g = cv.wait(g).unwrap();
            }
            g.pop_back().unwrap()
        };
        let (z, x, y, escuro) = k;
        let dir = pasta_tiles().join("osm").join(z.to_string());
        let arq = dir.join(format!("{x}_{y}.png"));
        if !arq.exists() {
            if let Some(b) = comum::rede::get("tile.openstreetmap.org", &format!("/{z}/{x}/{y}.png"), AGENTE, 2_000_000) {
                if b.starts_with(b"\x89PNG") {
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::fs::write(&arq, b);
                }
            }
        }
        let mut img = if arq.exists() { decodificar(&arq.to_string_lossy()) } else { None };
        if let Some((_, _, px)) = &mut img {
            estilo_apple(px, escuro);
        }
        let ptr = Box::into_raw(Box::new((k, img)));
        unsafe {
            if PostMessageW(HWND(h as *mut c_void), WM_TILE, WPARAM(0), LPARAM(ptr as isize)).is_err() {
                drop(Box::from_raw(ptr));
            }
        }
    }
}
/// Cores do Apple Maps (claro e escuro) aplicadas aos blocos do OpenStreetMap: cada pixel é classificado pela cor do
/// estilo padrão do OSM (fundo, água, vegetação, vias, texto) e repintado com a cor equivalente do Apple Maps,
/// misturada com a cor do texto pela claridade, para manter o antisserrilhado das bordas e das letras.
struct Paleta {
    terra: [f32; 3],
    quadra: [f32; 3],
    agua: [f32; 3],
    verde: [f32; 3],
    via: [f32; 3],
    via_maior: [f32; 3],
    texto: [f32; 3],
}
const CLARO: Paleta = Paleta {
    terra: [247.0, 246.0, 242.0],
    quadra: [236.0, 235.0, 231.0],
    agua: [158.0, 203.0, 246.0],
    verde: [196.0, 229.0, 181.0],
    via: [255.0, 255.0, 255.0],
    via_maior: [253.0, 219.0, 128.0],
    texto: [92.0, 96.0, 105.0],
};
const ESCURO: Paleta = Paleta {
    terra: [55.0, 67.0, 91.0],
    quadra: [63.0, 72.0, 95.0],
    agua: [36.0, 52.0, 119.0],
    verde: [27.0, 86.0, 90.0],
    via: [103.0, 117.0, 139.0],
    via_maior: [124.0, 137.0, 160.0],
    texto: [198.0, 211.0, 232.0],
};
fn mistura(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn estilo_apple(px: &mut [u8], escuro: bool) {
    let pl = if escuro { &ESCURO } else { &CLARO };
    for p in px.chunks_exact_mut(4) {
        let (b, g, r) = (p[0] as f32, p[1] as f32, p[2] as f32);
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        let ch = mx - mn;
        let out = if ch < 20.0 {
            // neutro: texto escuro -> fundo (242) -> vias brancas (255); quadras residenciais ficam entre os dois
            if mx >= 247.0 {
                mistura(pl.terra, pl.via, (mx - 244.0) / 9.0)
            } else if mx >= 236.0 {
                pl.terra
            } else if mx >= 200.0 {
                mistura(pl.quadra, pl.terra, (mx - 200.0) / 36.0)
            } else {
                mistura(pl.texto, pl.quadra, (mx - 60.0) / 140.0)
            }
        } else {
            let hue = if mx == r {
                60.0 * (((g - b) / ch).rem_euclid(6.0))
            } else if mx == g {
                60.0 * ((b - r) / ch + 2.0)
            } else {
                60.0 * ((r - g) / ch + 4.0)
            };
            let (cor, refl) = if (170.0..=230.0).contains(&hue) {
                (pl.agua, 223.0)
            } else if (65.0..170.0).contains(&hue) {
                (pl.verde, 209.0)
            } else if (250.0..330.0).contains(&hue) {
                (pl.quadra, 230.0) // fronteiras roxas: quase somem, como no Apple Maps
            } else if ch > 40.0 {
                (pl.via_maior, 246.0)
            } else {
                (pl.quadra, 235.0)
            };
            mistura(pl.texto, cor, (mx - 60.0) / (refl - 60.0))
        };
        p[0] = out[2] as u8;
        p[1] = out[1] as u8;
        p[2] = out[0] as u8;
        p[3] = 255;
    }
}

pub fn tile_chegou(k: TileKey, img: Option<(u32, u32, Vec<u8>)>) {
    if let (Some(img), Some(t)) = (img, c().mapa.tiles.get_mut(&k)) {
        t.px = Some(img);
        invalidate();
    }
}
fn tile(k: TileKey, now: u64) -> Option<ID2D1Bitmap> {
    let mp = &mut c().mapa;
    let t = mp.tiles.entry(k).or_default();
    t.used = now;
    if t.bmp.is_none() {
        if let Some((tw, th, px)) = t.px.take() {
            t.bmp = unsafe { bitmap_bgra(app2d::rt(), tw, th, &px) };
        }
    }
    if t.bmp.is_none() && !t.asked {
        t.asked = true;
        let q = mp
            .fila
            .get_or_insert_with(|| {
                let q: Fila<TileKey> = Arc::new((Mutex::new(VecDeque::new()), Condvar::new()));
                let h = wnd().0 as usize;
                for _ in 0..3 {
                    let q2 = q.clone();
                    std::thread::spawn(move || tile_worker(q2, h));
                }
                q
            })
            .clone();
        q.0.lock().unwrap().push_back(k);
        q.1.notify_one();
    }
    t.bmp.clone()
}

/// Foto recortada para preencher `r` (capa de grupo do mapa)
fn preencher(b: &ID2D1Bitmap, r: RectF, rad: f32) {
    unsafe {
        let rtt = app2d::rt();
        let bs = b.GetSize();
        let k = ((r.right - r.left) / bs.width).max((r.bottom - r.top) / bs.height);
        let (wd, hh) = (bs.width * k, bs.height * k);
        let (x0, y0) = ((r.left + r.right - wd) / 2.0, (r.top + r.bottom - hh) / 2.0);
        let bp = D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR };
        if let Ok(bb) = rtt.CreateBitmapBrush(b, Some(&bp), None) {
            bb.SetTransform(&mat::mul(&mat::scale(k, k, 0.0, 0.0), &mat::trans(x0, y0)));
            rtt.FillRoundedRectangle(&rr(r, rad, rad), &bb);
        }
    }
}

pub fn pintar_mapa(dark: bool) {
    let r = area();
    if !c().mapa.pronto && c().gps_pronto {
        enquadrar();
    }
    fill(r, if dark { rgb(38, 38, 40, 1.0) } else { rgb(236, 234, 228, 1.0) }, 0.0);
    if !c().gps_pronto {
        text(&tr("Lendo a biblioteca…"), tf("title"), r, if dark { rgb(152, 152, 157, 1.0) } else { rgb(134, 134, 139, 1.0) });
        return;
    }
    push_clip(r);
    let now = unsafe { GetTickCount64() };
    let (z, cx, cy) = (c().mapa.z, c().mapa.cx, c().mapa.cy);
    let (mx, my) = (((r.left + r.right) / 2.0) as f64, ((r.top + r.bottom) / 2.0) as f64);
    let n = 1i32 << z;
    let (tx0, tx1) = (((cx - mx + r.left as f64) / 256.0).floor() as i32, ((cx - mx + r.right as f64) / 256.0).floor() as i32);
    let (ty0, ty1) = (((cy - my + r.top as f64) / 256.0).floor() as i32, ((cy - my + r.bottom as f64) / 256.0).floor() as i32);
    for ty in ty0.max(0)..=ty1.min(n - 1) {
        for tx in tx0..=tx1 {
            let x = tx.rem_euclid(n);
            let sx = (tx as f64 * 256.0 - cx + mx) as f32;
            let sy = (ty as f64 * 256.0 - cy + my) as f32;
            if let Some(b) = tile((z, x, ty, dark), now) {
                unsafe {
                    app2d::rt().DrawBitmap(&b, Some(&rf(sx, sy, sx + 256.0, sy + 256.0)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                }
            }
        }
    }
    // grupos: cada foto entra no primeiro grupo a menos de 64 px
    let mut itens: Vec<usize> = (0..a().all.len()).filter(|&i| c().gps.contains_key(&a().all[i].path)).collect();
    itens.sort_by_key(|&i| std::cmp::Reverse(a().all[i].time));
    let mut grupos: Vec<(f64, f64, Vec<usize>)> = Vec::new();
    for i in itens {
        let (la, lo) = c().gps[&a().all[i].path];
        let (wx, wy) = mundo(la, lo, z);
        match grupos.iter_mut().find(|g| (g.0 - wx).hypot(g.1 - wy) < 64.0) {
            Some(g) => g.2.push(i),
            None => grupos.push((wx, wy, vec![i])),
        }
    }
    let lado = 64.0;
    c().mapa.grupos.clear();
    for (wx, wy, gi) in grupos {
        let (sx, sy) = ((wx - cx + mx) as f32, (wy - cy + my) as f32);
        if sx < r.left - lado || sx > r.right + lado || sy < r.top - lado || sy > r.bottom + lado {
            continue;
        }
        let rc = rf(sx - lado / 2.0, sy - lado / 2.0, sx + lado / 2.0, sy + lado / 2.0);
        fill(rf(rc.left - 1.0, rc.top + 1.0, rc.right + 1.0, rc.bottom + 3.0), rgb(0, 0, 0, 0.25), 12.0);
        fill(rf(rc.left - 3.0, rc.top - 3.0, rc.right + 3.0, rc.bottom + 3.0), rgb(255, 255, 255, 1.0), 12.0);
        let capa_i = melhor(&gi);
        let path = a().all[capa_i].path.clone();
        match thumb_bmp(&path, now) {
            Some(b) => preencher(&b, rc, 9.0),
            None => fill(rc, rgb(200, 200, 204, 1.0), 9.0),
        }
        if gi.len() > 1 {
            let t = gi.len().to_string();
            let w = 12.0 + 8.0 * t.len() as f32;
            let br = rf(rc.right - w + 8.0, rc.top - 10.0, rc.right + 8.0, rc.top + 10.0);
            fill(br, rgb(0, 136, 255, 1.0), 10.0);
            text(&t, tf("badge"), br, rgb(255, 255, 255, 1.0));
        }
        c().mapa.grupos.push((pt(sx, sy), lado / 2.0 + 3.0, gi));
    }
    let atr = "© OpenStreetMap";
    fill(rf(r.right - 116.0, r.bottom - 20.0, r.right, r.bottom), rgb(0, 0, 0, 0.35), 0.0);
    text(atr, tf("smallc"), rf(r.right - 116.0, r.bottom - 20.0, r.right, r.bottom), rgb(255, 255, 255, 0.9));
    pop_clip();
    if c().gps.is_empty() {
        text(&tr("Nenhuma Foto com Localização"), tf("title"), r, if dark { rgb(245, 245, 247, 1.0) } else { rgb(29, 29, 31, 1.0) });
    }
    if c().mapa.tiles.len() > 400 {
        c().mapa.tiles.retain(|_, t| t.bmp.is_none() || now - t.used <= 30000);
    }
}

/// Mouse no mapa; true se tratou
pub fn mouse_mapa(m: u32, x: f32, y: f32) -> bool {
    if !(principal() && a().view == V_LUGARES) {
        return false;
    }
    let r = area();
    match m {
        WM_LBUTTONDOWN if in_rect(&r, x, y) => {
            c().mapa.arrasto = Some((x, y, c().mapa.cx, c().mapa.cy, false));
            unsafe {
                SetCapture(wnd());
            }
            true
        }
        WM_MOUSEMOVE => {
            if let Some((x0, y0, cx, cy, mexeu)) = c().mapa.arrasto {
                let mexeu = mexeu || (x - x0).abs() + (y - y0).abs() > 4.0;
                c().mapa.cx = cx - (x - x0) as f64;
                c().mapa.cy = cy - (y - y0) as f64;
                c().mapa.arrasto = Some((x0, y0, cx, cy, mexeu));
                invalidate();
                return true;
            }
            false
        }
        WM_LBUTTONUP => {
            let Some((_, _, _, _, mexeu)) = c().mapa.arrasto.take() else { return false };
            unsafe {
                let _ = ReleaseCapture();
            }
            if !mexeu {
                if let Some(g) = c().mapa.grupos.iter().rev().find(|g| (g.0.x - x).hypot(g.0.y - y) <= g.1).map(|g| g.2.clone()) {
                    abrir_grupo(g);
                }
            }
            true
        }
        WM_LBUTTONDBLCLK if in_rect(&r, x, y) => {
            zoom_mapa(1, Some((x, y)));
            true
        }
        _ => false,
    }
}
fn abrir_grupo(mut itens: Vec<usize>) {
    itens.sort_by_key(|&i| a().all[i].time);
    let pos = centro(&itens);
    let (geo, titulo) = match pos {
        Some((la, lo)) => (Some(chave_geo(la, lo)), nome_lugar(la, lo).unwrap_or_else(|| tr("Lugares"))),
        None => (None, tr("Lugares")),
    };
    c().sub = Some(Sub { titulo, itens, geo, pos, pessoa: None, album: None, tipo: None });
    a().sel = -1;
    filter();
    a().scroll = scroll_start();
    invalidate();
}

/// Abre o Mapas do WacOS (o Apple Maps da web) no lugar das fotos abertas
pub fn abrir_no_mapas() {
    let Some(sub) = &c().sub else { return };
    let Some((la, lo)) = sub.pos else { return };
    let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())) else { return };
    let q = comum::rede::url_encode(&sub.titulo);
    let url = format!("https://maps.apple.com/?ll={la:.5},{lo:.5}&z=14&q={q}");
    let _ = std::process::Command::new(dir.join("WacOSMaps.exe")).arg("--url").arg(url).spawn();
}
pub fn tem_lugar() -> bool {
    c().sub.as_ref().is_some_and(|s| s.pos.is_some())
}
