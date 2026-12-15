//! Pessoas do Fotos (só no desenho novo, Tahoe e Golden Gate), como "Pessoas" do Fotos do Mac.
//! Os rostos das fotos são achados pelo YuNet e comparados pelo SFace (modelos ONNX do OpenCV Zoo, baixados uma vez
//! para %LOCALAPPDATA%\WacOS\Modelos e conferidos pelo SHA-256), rodando no Windows ML do próprio Windows (GPU pelo
//! DirectX, ou CPU). Cada rosto vira um vetor de 128 números; rostos parecidos (média do cosseno acima do limiar) são a
//! mesma pessoa. Os rostos ficam em fotos-rostos.txt (só as fotos novas ou mudadas são lidas de novo) e os nomes em
//! fotos-pessoas.txt, com o centro dos rostos de cada pessoa, para o nome achar a pessoa depois de reagrupar.

use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use comum::windows::AI::MachineLearning::*;
use comum::windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};

use super::*;

pub const WM_ROSTOS: u32 = WM_APP + 9;
pub const V_PESSOAS: i32 = 7;
/// Prefixo do pedido de miniatura de rosto: "\u{2}x,y,w,h\u{3}caminho" (caixa em frações da foto)
pub const FACE: &str = "\u{2}";
const LIMIAR: f32 = 0.40;
const LIMIAR_NOME: f32 = 0.55;
const MIN_FOTOS: usize = 3;
const LADO: usize = 640;
const EMB: usize = 128;

struct Modelo {
    arq: &'static str,
    url: &'static str,
    bytes: u64,
    sha256: &'static str,
}
const YUNET: Modelo = Modelo {
    arq: "face_detection_yunet_2023mar.onnx",
    url: "https://media.githubusercontent.com/media/opencv/opencv_zoo/main/models/face_detection_yunet/face_detection_yunet_2023mar.onnx",
    bytes: 232_589,
    sha256: "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4",
};
const SFACE: Modelo = Modelo {
    arq: "face_recognition_sface_2021dec.onnx",
    url: "https://media.githubusercontent.com/media/opencv/opencv_zoo/main/models/face_recognition_sface/face_recognition_sface_2021dec.onnx",
    bytes: 38_696_353,
    sha256: "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79",
};
/// Onde os 5 pontos (olhos, nariz, cantos da boca) ficam no rosto de 112x112 que o SFace espera
const ALVO: [[f32; 2]; 5] = [[38.2946, 51.6963], [73.5318, 51.5014], [56.0252, 71.7366], [41.5493, 92.3655], [70.7299, 92.2041]];

pub struct Rosto {
    pub path: String,
    /// x, y, largura, altura em frações da foto (já girada pelo EXIF)
    pub caixa: [f32; 4],
    pub emb: Vec<f32>,
}
pub struct Pessoa {
    /// índices em `all`, por data
    pub itens: Vec<usize>,
    /// rosto da capa (índice em `rostos`)
    pub capa: usize,
    pub nome: String,
    pub centro: Vec<f32>,
}
/// O que a thread manda: em que passo está, e os rostos de cada foto lida
pub enum Aviso {
    Baixando,
    Analisando(usize),
    Lote(Vec<(String, u64, Vec<([f32; 4], Vec<f32>)>)>),
    Fim,
    Erro,
}

#[derive(Default)]
pub struct Pessoas {
    pub rostos: Vec<Rosto>,
    /// caminho -> hora da foto quando foi lida
    pub vistos: HashMap<String, u64>,
    pub carregado: bool,
    pub lista: Vec<Pessoa>,
    pub nomes: Vec<(String, Vec<f32>)>,
    pub rodando: bool,
    pub de_novo: bool,
    /// 0 parado, 1 baixando os modelos, 2 lendo os rostos, 3 erro
    pub fase: u8,
    pub feitos: usize,
    pub total: usize,
}

fn p() -> &'static mut Pessoas {
    &mut a().pes
}

fn pasta_modelos() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
    Path::new(&base).join("WacOS").join("Modelos")
}
fn sistema(exe: &str) -> String {
    format!("{}\\System32\\{exe}", std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()))
}
/// o modelo no disco, baixando com o curl do Windows se faltar; só vale se o SHA-256 bater
fn garantir(m: &Modelo, h: usize) -> Option<PathBuf> {
    let dir = pasta_modelos();
    let dest = dir.join(m.arq);
    if std::fs::metadata(&dest).map(|x| x.len()).ok() == Some(m.bytes) {
        return Some(dest);
    }
    avisar(h, Aviso::Baixando);
    let _ = std::fs::create_dir_all(&dir);
    let tmp = dir.join(format!("{}.part", m.arq));
    let _ = std::fs::remove_file(&tmp);
    use std::os::windows::process::CommandExt;
    let ok = std::process::Command::new(sistema("curl.exe"))
        .args(["-L", "-f", "-s", "--retry", "3", "-o", &tmp.to_string_lossy(), m.url])
        .creation_flags(0x0800_0000)
        .status()
        .is_ok_and(|s| s.success());
    if !ok || std::fs::metadata(&tmp).map(|x| x.len()).ok() != Some(m.bytes) || comum::whisper::sha256(&tmp) != m.sha256 {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    std::fs::rename(&tmp, &dest).ok()?;
    Some(dest)
}

fn sessao(arq: &Path) -> Option<LearningModelSession> {
    let m = LearningModel::LoadFromFilePath(&HSTRING::from(arq.as_os_str())).ok()?;
    for k in [LearningModelDeviceKind::DirectXHighPerformance, LearningModelDeviceKind::Cpu] {
        if let Ok(d) = LearningModelDevice::Create(k) {
            if let Ok(s) = LearningModelSession::CreateFromModelOnDevice(&m, &d) {
                return Some(s);
            }
        }
    }
    None
}
/// Roda o modelo com as entradas (nome, forma, dados) e devolve as saídas pedidas; entrada que o modelo não tem
/// (as constantes do SFace, que alguns Windows mostram como entrada) é ignorada
fn rodar(s: &LearningModelSession, entradas: &[(&str, &[i64], &[f32])], saidas: &[&str]) -> Option<Vec<Vec<f32>>> {
    let b = LearningModelBinding::CreateFromSession(s).ok()?;
    for (k, (n, forma, d)) in entradas.iter().enumerate() {
        let t = TensorFloat::CreateFromShapeArrayAndDataArray(forma, d).ok()?;
        if b.Bind(&HSTRING::from(*n), &t).is_err() && k == 0 {
            return None;
        }
    }
    let r = s.Evaluate(&b, &HSTRING::new()).ok()?;
    if !r.Succeeded().unwrap_or(false) {
        return None;
    }
    let o = r.Outputs().ok()?;
    let mut res = Vec::new();
    for n in saidas {
        let t: TensorFloat = o.Lookup(&HSTRING::from(*n)).ok()?.cast().ok()?;
        let v = t.GetAsVectorView().ok()?;
        let mut d = vec![0f32; v.Size().ok()? as usize];
        v.GetMany(0, &mut d).ok()?;
        res.push(d);
    }
    Some(res)
}

/// o pixel (x, y) com interpolação, BGRA; fora da foto é preto
fn amostra(px: &[u8], w: usize, h: usize, x: f32, y: f32) -> [f32; 4] {
    if x < -0.5 || y < -0.5 || x > w as f32 - 0.5 || y > h as f32 - 0.5 {
        return [0.0; 4];
    }
    let (x, y) = (x.clamp(0.0, (w - 1) as f32), y.clamp(0.0, (h - 1) as f32));
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let mut o = [0f32; 4];
    for c in 0..4 {
        let g = |xx: usize, yy: usize| px[(yy * w + xx) * 4 + c] as f32;
        let top = g(x0, y0) * (1.0 - fx) + g(x1, y0) * fx;
        let bot = g(x0, y1) * (1.0 - fx) + g(x1, y1) * fx;
        o[c] = top * (1.0 - fy) + bot * fy;
    }
    o
}

/// (caixa x, y, w, h, os 5 pontos, nota) em pixels da foto
type Achado = ([f32; 4], [f32; 10], f32);

fn detectar(s: &LearningModelSession, w: usize, h: usize, px: &[u8]) -> Vec<Achado> {
    let k = LADO as f32 / w.max(h) as f32;
    let (nw, nh) = (((w as f32 * k).round() as usize).min(LADO), ((h as f32 * k).round() as usize).min(LADO));
    let plano = LADO * LADO;
    let mut inp = vec![0f32; 3 * plano];
    for y in 0..nh {
        for x in 0..nw {
            let c = amostra(px, w, h, (x as f32 + 0.5) / k - 0.5, (y as f32 + 0.5) / k - 0.5);
            // YuNet quer BGR de 0 a 255, como o blobFromImage do OpenCV
            for ch in 0..3 {
                inp[ch * plano + y * LADO + x] = c[ch];
            }
        }
    }
    let nomes = ["cls_8", "cls_16", "cls_32", "obj_8", "obj_16", "obj_32", "bbox_8", "bbox_16", "bbox_32", "kps_8", "kps_16", "kps_32"];
    let forma = [1i64, 3, LADO as i64, LADO as i64];
    let Some(o) = rodar(s, &[("input", &forma, &inp)], &nomes) else { return Vec::new() };
    let mut achados: Vec<Achado> = Vec::new();
    for (n, passo) in [8usize, 16, 32].into_iter().enumerate() {
        let cols = LADO / passo;
        let (cls, obj, bb, kp) = (&o[n], &o[3 + n], &o[6 + n], &o[9 + n]);
        for i in 0..cls.len().min(obj.len()) {
            let nota = (cls[i].clamp(0.0, 1.0) * obj[i].clamp(0.0, 1.0)).sqrt();
            if nota < 0.85 {
                continue;
            }
            let (c, r) = ((i % cols) as f32, (i / cols) as f32);
            let st = passo as f32;
            let cx = (c + bb[i * 4]) * st;
            let cy = (r + bb[i * 4 + 1]) * st;
            let bw = bb[i * 4 + 2].exp() * st;
            let bh = bb[i * 4 + 3].exp() * st;
            if bw.min(bh) < 20.0 {
                continue;
            }
            let mut pts = [0f32; 10];
            for j in 0..5 {
                pts[j * 2] = (kp[i * 10 + j * 2] + c) * st / k;
                pts[j * 2 + 1] = (kp[i * 10 + j * 2 + 1] + r) * st / k;
            }
            achados.push(([(cx - bw / 2.0) / k, (cy - bh / 2.0) / k, bw / k, bh / k], pts, nota));
        }
    }
    achados.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut fica: Vec<Achado> = Vec::new();
    for a_ in achados {
        if fica.iter().all(|f| iou(&f.0, &a_.0) < 0.3) {
            fica.push(a_);
        }
    }
    fica
}
fn iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = (a[0] + a[2]).min(b[0] + b[2]);
    let y1 = (a[1] + a[3]).min(b[1] + b[3]);
    let i = (x1 - x0).max(0.0) * (y1 - y0).max(0.0);
    i / (a[2] * a[3] + b[2] * b[3] - i).max(1e-6)
}

/// O rosto endireitado pelos 5 pontos (semelhança: escala, giro e deslocamento), 112x112 RGB, e o vetor do SFace
fn vetor(s: &LearningModelSession, w: usize, h: usize, px: &[u8], pts: &[f32; 10]) -> Option<Vec<f32>> {
    let (mut ms, mut md) = ([0f32; 2], [0f32; 2]);
    for j in 0..5 {
        ms[0] += pts[j * 2] / 5.0;
        ms[1] += pts[j * 2 + 1] / 5.0;
        md[0] += ALVO[j][0] / 5.0;
        md[1] += ALVO[j][1] / 5.0;
    }
    let (mut na, mut nb, mut den) = (0f32, 0f32, 0f32);
    for j in 0..5 {
        let (sx, sy) = (pts[j * 2] - ms[0], pts[j * 2 + 1] - ms[1]);
        let (dx, dy) = (ALVO[j][0] - md[0], ALVO[j][1] - md[1]);
        na += sx * dx + sy * dy;
        nb += sx * dy - sy * dx;
        den += sx * sx + sy * sy;
    }
    if den < 1e-3 {
        return None;
    }
    let (ca, cb) = (na / den, nb / den);
    let det = ca * ca + cb * cb;
    let tx = md[0] - (ca * ms[0] - cb * ms[1]);
    let ty = md[1] - (cb * ms[0] + ca * ms[1]);
    let plano = 112 * 112;
    let mut inp = vec![0f32; 3 * plano];
    for v in 0..112 {
        for u in 0..112 {
            let (dx, dy) = (u as f32 - tx, v as f32 - ty);
            let sx = (ca * dx + cb * dy) / det;
            let sy = (-cb * dx + ca * dy) / det;
            let c = amostra(px, w, h, sx, sy);
            // SFace quer RGB (o OpenCV troca o BGR); a escala 127,5 e 1/128 está dentro do modelo
            inp[v * 112 + u] = c[2];
            inp[plano + v * 112 + u] = c[1];
            inp[2 * plano + v * 112 + u] = c[0];
        }
    }
    let um = [1i64];
    let o = rodar(s, &[("data", &[1, 3, 112, 112], &inp), ("scalar_op1", &um, &[127.5]), ("scalar_op2", &um, &[0.0078125])], &["fc1"])?;
    let mut e = o.into_iter().next()?;
    let n = e.iter().map(|x| x * x).sum::<f32>().sqrt();
    if e.len() != EMB || n < 1e-6 {
        return None;
    }
    e.iter_mut().for_each(|x| *x /= n);
    Some(e)
}

fn avisar(h: usize, a_: Aviso) {
    let ptr = Box::into_raw(Box::new(a_));
    unsafe {
        if PostMessageW(HWND(h as *mut c_void), WM_ROSTOS, WPARAM(0), LPARAM(ptr as isize)).is_err() {
            drop(Box::from_raw(ptr));
        }
    }
}

fn trabalhar(itens: Vec<(String, u64)>, h: usize) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
    let (Some(fy), Some(fs)) = (garantir(&YUNET, h), garantir(&SFACE, h)) else { return avisar(h, Aviso::Erro) };
    let (Some(det), Some(rec)) = (sessao(&fy), sessao(&fs)) else { return avisar(h, Aviso::Erro) };
    avisar(h, Aviso::Analisando(itens.len()));
    let mut lote = Vec::new();
    let mut t0 = std::time::Instant::now();
    for (path, t) in itens {
        let mut rostos = Vec::new();
        if let Some((w, hh, px)) = decodificar_lado(&path, 1280) {
            let (w, hh) = (w as usize, hh as usize);
            for (caixa, pts, _) in detectar(&det, w, hh, &px) {
                if let Some(e) = vetor(&rec, w, hh, &px, &pts) {
                    let fr = [caixa[0] / w as f32, caixa[1] / hh as f32, caixa[2] / w as f32, caixa[3] / hh as f32];
                    rostos.push((fr, e));
                }
            }
        }
        lote.push((path, t, rostos));
        if lote.len() >= 40 || t0.elapsed().as_secs() >= 3 {
            avisar(h, Aviso::Lote(std::mem::take(&mut lote)));
            t0 = std::time::Instant::now();
        }
    }
    if !lote.is_empty() {
        avisar(h, Aviso::Lote(lote));
    }
    avisar(h, Aviso::Fim);
}

fn carregar() {
    let p = p();
    p.carregado = true;
    let mut fotos: HashMap<String, (u64, Vec<([f32; 4], Vec<f32>)>)> = HashMap::new();
    let mut atual: Option<String> = None;
    let mut linhas = 0usize;
    for l in std::fs::read_to_string(data_path("fotos-rostos.txt")).unwrap_or_default().lines() {
        linhas += 1;
        let v: Vec<&str> = l.split('\t').collect();
        match v.first() {
            Some(&"P") if v.len() == 3 => {
                let t = v[1].parse().unwrap_or(0);
                fotos.insert(v[2].to_string(), (t, Vec::new()));
                atual = Some(v[2].to_string());
            }
            Some(&"R") if v.len() == 6 => {
                let cx: Vec<f32> = v[1..5].iter().filter_map(|x| x.parse().ok()).collect();
                let e: Vec<f32> = v[5].split(',').filter_map(|x| x.parse().ok()).collect();
                if let (Some(k), 4, EMB) = (&atual, cx.len(), e.len()) {
                    if let Some(f) = fotos.get_mut(k) {
                        f.1.push(([cx[0], cx[1], cx[2], cx[3]], e));
                    }
                }
            }
            _ => {}
        }
    }
    let mut n = 0;
    for (path, (t, rs)) in fotos {
        n += 1 + rs.len();
        p.vistos.insert(path.clone(), t);
        for (caixa, emb) in rs {
            p.rostos.push(Rosto { path: path.clone(), caixa, emb });
        }
    }
    // registros repetidos (fotos lidas de novo): regrava só o que vale
    if linhas > n {
        regravar();
    }
    for l in std::fs::read_to_string(data_path("fotos-pessoas.txt")).unwrap_or_default().lines() {
        if let Some((nome, c)) = l.split_once('\t') {
            let c: Vec<f32> = c.split(',').filter_map(|x| x.parse().ok()).collect();
            if c.len() == EMB && !nome.is_empty() {
                p.nomes.push((nome.to_string(), c));
            }
        }
    }
}
fn registro(path: &str, t: u64, rs: &[([f32; 4], &[f32])]) -> String {
    let mut s = format!("P\t{t}\t{path}\n");
    for (c, e) in rs {
        let v: Vec<String> = e.iter().map(|x| format!("{x:.4}")).collect();
        s.push_str(&format!("R\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{}\n", c[0], c[1], c[2], c[3], v.join(",")));
    }
    s
}
fn regravar() {
    let p = p();
    let mut por: HashMap<&str, Vec<([f32; 4], &[f32])>> = HashMap::new();
    for r in &p.rostos {
        por.entry(&r.path).or_default().push((r.caixa, &r.emb));
    }
    let mut s = String::new();
    for (path, t) in &p.vistos {
        s.push_str(&registro(path, *t, por.get(path.as_str()).map(|v| v.as_slice()).unwrap_or(&[])));
    }
    let _ = std::fs::write(data_path("fotos-rostos.txt"), s);
}
fn salvar_nomes() {
    let s: String = p().nomes.iter().map(|(n, c)| format!("{n}\t{}\n", c.iter().map(|x| format!("{x:.4}")).collect::<Vec<_>>().join(","))).collect();
    let _ = std::fs::write(data_path("fotos-pessoas.txt"), s);
}

/// Depois da varredura: lê os rostos das fotos novas ou mudadas numa thread
pub fn iniciar() {
    if !p().carregado {
        carregar();
        agrupar();
    }
    if p().rodando {
        p().de_novo = true;
        return;
    }
    let itens: Vec<(String, u64)> = a().all.iter().filter(|i| !i.video && !i.shot && i.lixo.is_none() && p().vistos.get(&i.path) != Some(&i.time)).map(|i| (i.path.clone(), i.time)).collect();
    agrupar();
    if itens.is_empty() {
        return;
    }
    p().rodando = true;
    p().feitos = 0;
    p().total = itens.len();
    let h = wnd().0 as usize;
    std::thread::spawn(move || trabalhar(itens, h));
}

pub fn aviso(av: Aviso) {
    let p = p();
    match av {
        Aviso::Baixando => p.fase = 1,
        Aviso::Analisando(n) => {
            p.fase = 2;
            p.total = n;
        }
        Aviso::Lote(v) => {
            let mut s = String::new();
            let novos: HashSet<String> = v.iter().map(|x| x.0.clone()).collect();
            p.rostos.retain(|r| !novos.contains(&r.path));
            for (path, t, rs) in v {
                let refs: Vec<([f32; 4], &[f32])> = rs.iter().map(|(c, e)| (*c, e.as_slice())).collect();
                s.push_str(&registro(&path, t, &refs));
                p.vistos.insert(path.clone(), t);
                for (caixa, emb) in rs {
                    p.rostos.push(Rosto { path: path.clone(), caixa, emb });
                }
                p.feitos += 1;
            }
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(data_path("fotos-rostos.txt")) {
                let _ = f.write_all(s.as_bytes());
            }
            agrupar();
        }
        Aviso::Fim | Aviso::Erro => {
            p.fase = if matches!(av, Aviso::Erro) { 3 } else { 0 };
            p.rodando = false;
            if std::mem::take(&mut p.de_novo) {
                iniciar();
            }
        }
    }
    if a().view == V_PESSOAS {
        colecoes::atualizar_sub_pessoa();
        filter();
    }
}

fn cos(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn normalizar(mut v: Vec<f32>) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
    v.iter_mut().for_each(|x| *x /= n);
    v
}

/// Junta os rostos em pessoas: ligação pela média (a média do cosseno entre todos os pares de dois grupos), que
/// separa bem duas pessoas parecidas; a matriz é atualizada a cada junção (Lance-Williams)
fn agrupar() {
    let idx: HashMap<&str, usize> = a().all.iter().enumerate().filter(|(_, i)| !i.video).map(|(k, i)| (i.path.as_str(), k)).collect();
    let p = p();
    let fs: Vec<usize> = (0..p.rostos.len()).filter(|&k| idx.contains_key(p.rostos[k].path.as_str())).collect();
    let n = fs.len();
    let mut membros: Vec<Vec<usize>> = (0..n).map(|k| vec![fs[k]]).collect();
    if n > 1 && n <= 5000 {
        let mut s = vec![0f32; n * n];
        for i in 0..n {
            for j in i + 1..n {
                let v = cos(&p.rostos[fs[i]].emb, &p.rostos[fs[j]].emb);
                s[i * n + j] = v;
                s[j * n + i] = v;
            }
        }
        let mut vivo = vec![true; n];
        let mut tam = vec![1f32; n];
        let melhor_de = |s: &[f32], vivo: &[bool], i: usize| -> usize {
            let mut b = usize::MAX;
            let mut bv = f32::MIN;
            for j in 0..n {
                if j != i && vivo[j] && s[i * n + j] > bv {
                    bv = s[i * n + j];
                    b = j;
                }
            }
            b
        };
        let mut melhor: Vec<usize> = (0..n).map(|i| melhor_de(&s, &vivo, i)).collect();
        loop {
            let mut bi = usize::MAX;
            let mut bv = f32::MIN;
            for i in 0..n {
                if vivo[i] && melhor[i] != usize::MAX && s[i * n + melhor[i]] > bv {
                    bv = s[i * n + melhor[i]];
                    bi = i;
                }
            }
            if bi == usize::MAX || bv < LIMIAR {
                break;
            }
            let (i, j) = (bi, melhor[bi]);
            for k in 0..n {
                if vivo[k] && k != i && k != j {
                    let v = (tam[i] * s[i * n + k] + tam[j] * s[j * n + k]) / (tam[i] + tam[j]);
                    s[i * n + k] = v;
                    s[k * n + i] = v;
                }
            }
            tam[i] += tam[j];
            vivo[j] = false;
            let mj = std::mem::take(&mut membros[j]);
            membros[i].extend(mj);
            melhor[j] = usize::MAX;
            for k in 0..n {
                if !vivo[k] {
                    continue;
                }
                if k == i || melhor[k] == i || melhor[k] == j {
                    melhor[k] = melhor_de(&s, &vivo, k);
                } else if s[k * n + i] > s[k * n + melhor[k]] {
                    melhor[k] = i;
                }
            }
        }
    }
    let mut lista: Vec<Pessoa> = Vec::new();
    for m in membros.into_iter().filter(|m| !m.is_empty()) {
        let mut itens: Vec<usize> = m.iter().map(|&r| idx[p.rostos[r].path.as_str()]).collect();
        itens.sort_unstable();
        itens.dedup();
        if itens.len() < MIN_FOTOS {
            continue;
        }
        itens.sort_by_key(|&i| a().all[i].time);
        let mut c = vec![0f32; EMB];
        for &r in &m {
            for (x, y) in c.iter_mut().zip(&p.rostos[r].emb) {
                *x += y;
            }
        }
        // capa: o rosto maior entre os mais típicos da pessoa
        let c = normalizar(c);
        let capa = *m
            .iter()
            .max_by(|&&x, &&y| {
                let nota = |r: usize| cos(&p.rostos[r].emb, &c) + (p.rostos[r].caixa[2] * p.rostos[r].caixa[3]).sqrt();
                nota(x).total_cmp(&nota(y))
            })
            .unwrap();
        lista.push(Pessoa { itens, capa, nome: String::new(), centro: c });
    }
    // os nomes salvos vão para a pessoa mais parecida (cada nome numa pessoa só)
    let mut pares: Vec<(f32, usize, usize)> = Vec::new();
    for (k, (_, c)) in p.nomes.iter().enumerate() {
        for (q, pe) in lista.iter().enumerate() {
            let v = cos(c, &pe.centro);
            if v >= LIMIAR_NOME {
                pares.push((v, k, q));
            }
        }
    }
    pares.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (mut usado_n, mut usado_p) = (HashSet::new(), HashSet::new());
    for (_, k, q) in pares {
        if !usado_n.contains(&k) && !usado_p.contains(&q) {
            usado_n.insert(k);
            usado_p.insert(q);
            lista[q].nome = p.nomes[k].0.clone();
        }
    }
    lista.sort_by(|x, y| x.nome.is_empty().cmp(&y.nome.is_empty()).then(y.itens.len().cmp(&x.itens.len())));
    p.lista = lista;
}

/// Dá (ou tira, com nome vazio) o nome da pessoa com este centro
pub fn nomear(centro: &[f32], nome: &str) {
    let p = p();
    p.nomes.retain(|(_, c)| cos(c, centro) < LIMIAR_NOME);
    let nome = nome.trim();
    if !nome.is_empty() {
        p.nomes.push((nome.to_string(), centro.to_vec()));
    }
    salvar_nomes();
    agrupar();
}
/// A pessoa (índice em `lista`) mais parecida com este centro
pub fn achar(centro: &[f32]) -> Option<usize> {
    let l = &p().lista;
    (0..l.len()).map(|k| (cos(&l[k].centro, centro), k)).filter(|x| x.0 >= LIMIAR_NOME).max_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
}

/// Linha de estado embaixo do título (enquanto lê os rostos)
pub fn estado() -> Option<String> {
    let p = p();
    match p.fase {
        1 => Some(tr("Baixando o modelo de rostos…")),
        2 if p.rodando => Some(cf!(tr("Analisando rostos… %d de %d"), p.feitos as i32, p.total as i32)),
        3 => Some(tr("Não foi possível analisar os rostos")),
        _ => None,
    }
}

/// Cartões das pessoas: círculos com o rosto, nome e quantidade embaixo, como no Mac; devolve a altura usada
pub fn layout_cartoes(x0: f32, wd: f32, y0: f32) -> f32 {
    let gap = 18.0;
    let cols = (((wd + gap) / (150.0 + gap)) as i32).max(1);
    let cw = ((wd - (cols - 1) as f32 * gap) / cols as f32).min(220.0);
    let ch = cw + 44.0;
    let n = p().lista.len();
    let tb = a().tb;
    for k in 0..n {
        let (col, row) = (k as i32 % cols, k as i32 / cols);
        let x = x0 + col as f32 * (cw + gap);
        let y = y0 + 8.0 + row as f32 * (ch + gap);
        let pe = &p().lista[k];
        a().cells.push(Cell { idx: k, r: rf(x, tb + y, x + cw, tb + y + ch), card: 4, year: 0, ym: 0, count: pe.itens.len(), capa: pe.itens[0] });
    }
    let rows = (n as i32 + cols - 1) / cols;
    8.0 + rows as f32 * (ch + gap)
}
pub fn chave_rosto(r: &Rosto) -> String {
    let c = r.caixa;
    format!("{FACE}{:.4},{:.4},{:.4},{:.4}\u{3}{}", c[0], c[1], c[2], c[3], r.path)
}
pub fn desenhar(c: &Cell, r: RectF, dark: bool, now: u64) {
    let Some(pe) = p().lista.get(c.idx) else { return };
    let (nome, capa) = (pe.nome.clone(), pe.capa);
    let d = r.right - r.left;
    let circ = rf(r.left, r.top, r.right, r.top + d);
    let key = chave_rosto(&p().rostos[capa]);
    let bmp = thumb_bmp(&key, now);
    unsafe {
        let rtt = app2d::rt();
        let el = D2D1_ELLIPSE { point: pt(r.left + d / 2.0, r.top + d / 2.0), radiusX: d / 2.0, radiusY: d / 2.0 };
        match &bmp {
            Some(b) => {
                let bs = b.GetSize();
                let k = (d / bs.width).max(d / bs.height);
                let bp = D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR };
                if let Ok(bb) = rtt.CreateBitmapBrush(b, Some(&bp), None) {
                    bb.SetTransform(&mat::mul(&mat::scale(k, k, 0.0, 0.0), &mat::trans(circ.left, circ.top)));
                    rtt.FillEllipse(&el, &bb);
                }
            }
            None => fill(circ, if dark { rgb(48, 48, 50, 1.0) } else { rgb(225, 225, 228, 1.0) }, d / 2.0),
        }
    }
    let text_c = if dark { rgb(245, 245, 247, 1.0) } else { rgb(29, 29, 31, 1.0) };
    let gray = if dark { rgb(152, 152, 157, 1.0) } else { rgb(134, 134, 139, 1.0) };
    let n = if c.count == 1 { tr("1 Foto") } else { cf!(tr("%d Fotos"), c.count as i32) };
    if nome.is_empty() {
        text(&n, tf("smallc"), rf(r.left, r.top + d + 8.0, r.right, r.top + d + 26.0), gray);
    } else {
        text(&nome, tf("pname"), rf(r.left, r.top + d + 6.0, r.right, r.top + d + 26.0), text_c);
        text(&n, tf("smallc"), rf(r.left, r.top + d + 24.0, r.right, r.top + d + 42.0), gray);
    }
}

/// O recorte quadrado em volta do rosto, para a miniatura redonda (na thread das miniaturas)
pub fn recorte(key: &str, px_lado: u32) -> Option<(u32, u32, Vec<u8>)> {
    let (cx, path) = key.strip_prefix(FACE)?.split_once('\u{3}')?;
    let c: Vec<f32> = cx.split(',').filter_map(|x| x.parse().ok()).collect();
    if c.len() != 4 {
        return None;
    }
    let (w, h, px) = decodificar_lado(path, 1600)?;
    let (wf, hf) = (w as f32, h as f32);
    let (mx, my) = ((c[0] + c[2] / 2.0) * wf, (c[1] + c[3] / 2.0) * hf);
    let lado = ((c[2] * wf).max(c[3] * hf) * 1.9).min(wf.min(hf)).max(8.0);
    let x0 = (mx - lado / 2.0).clamp(0.0, wf - lado);
    let y0 = (my - lado / 2.0).clamp(0.0, hf - lado);
    let n = px_lado as usize;
    let k = lado / n as f32;
    let mut o = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let s = amostra(&px, w as usize, h as usize, x0 + (x as f32 + 0.5) * k - 0.5, y0 + (y as f32 + 0.5) * k - 0.5);
            let i = (y * n + x) * 4;
            o[i] = s[0] as u8;
            o[i + 1] = s[1] as u8;
            o[i + 2] = s[2] as u8;
            o[i + 3] = 255;
        }
    }
    Some((px_lado, px_lado, o))
}

/// Teste pela linha de comando: lê os rostos destas fotos e mostra as pessoas (WacOSPhotos.exe --teste-rostos f1 f2…)
pub fn teste(fotos: &[String]) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let (Some(fy), Some(fs)) = (garantir(&YUNET, 0), garantir(&SFACE, 0)) else { return println!("sem modelos") };
    let (Some(det), Some(rec)) = (sessao(&fy), sessao(&fs)) else { return println!("sem Windows ML") };
    let t0 = std::time::Instant::now();
    let mut todos: Vec<(String, Vec<f32>)> = Vec::new();
    for f in fotos {
        let Some((w, h, px)) = decodificar_lado(f, 1280) else { continue };
        let ach = detectar(&det, w as usize, h as usize, &px);
        println!("{f}: {} rostos", ach.len());
        for (_, pts, nota) in ach {
            if let Some(e) = vetor(&rec, w as usize, h as usize, &px, &pts) {
                println!("  nota {nota:.2}");
                todos.push((f.clone(), e));
            }
        }
    }
    println!("{} rostos em {:?}", todos.len(), t0.elapsed());
    for i in 0..todos.len() {
        let mut v: Vec<(f32, usize)> = (0..todos.len()).filter(|&j| j != i).map(|j| (cos(&todos[i].1, &todos[j].1), j)).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        if let Some((s, j)) = v.first() {
            println!("{} ~ {} {s:.2}", todos[i].0, todos[*j].0);
        }
    }
}
