//! Álbuns do Fotos (só no desenho novo, Tahoe e Golden Gate), como "Meus Álbuns" do Fotos do Mac: álbuns que a
//! pessoa cria, com as fotos que ela põe neles (menu da foto > Adicionar ao Álbum). A foto não sai do lugar: o álbum
//! só guarda o caminho. Ficam em fotos-albuns.txt ("A<tab>nome" e, embaixo, "F<tab>caminho" de cada foto).

use super::*;

pub const V_ALBUNS: i32 = 8;
/// onde começa a lista de álbuns na barra lateral, e a altura de cada linha
pub const Y_ALBUNS: f32 = 452.0;
pub const LINHA: f32 = 32.0;

#[derive(Default)]
pub struct Albuns {
    pub lista: Vec<(String, Vec<String>)>,
    pub carregado: bool,
}

fn al() -> &'static mut Albuns {
    let a_ = &mut a().alb;
    if !a_.carregado {
        a_.carregado = true;
        let mut atual: Option<usize> = None;
        for l in std::fs::read_to_string(data_path("fotos-albuns.txt")).unwrap_or_default().lines() {
            match l.split_once('\t') {
                Some(("A", n)) if !n.is_empty() => {
                    a_.lista.push((n.to_string(), Vec::new()));
                    atual = Some(a_.lista.len() - 1);
                }
                Some(("F", p)) => {
                    if let Some(k) = atual {
                        a_.lista[k].1.push(p.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    a_
}
fn salvar() {
    let mut s = String::new();
    for (n, fs) in &al().lista {
        s.push_str(&format!("A\t{n}\n"));
        for f in fs {
            s.push_str(&format!("F\t{f}\n"));
        }
    }
    let _ = std::fs::write(data_path("fotos-albuns.txt"), s);
}

pub fn nomes() -> Vec<String> {
    al().lista.iter().map(|x| x.0.clone()).collect()
}
fn achar(nome: &str) -> Option<usize> {
    al().lista.iter().position(|x| x.0 == nome)
}
/// Fotos do álbum que ainda existem na biblioteca (índices em `all`), por data
pub fn itens(nome: &str) -> Vec<usize> {
    let Some(k) = achar(nome) else { return Vec::new() };
    let idx: std::collections::HashMap<&str, usize> = a().all.iter().enumerate().map(|(i, x)| (x.path.as_str(), i)).collect();
    let mut v: Vec<usize> = al().lista[k].1.iter().filter_map(|p| idx.get(p.as_str()).copied()).collect();
    v.sort_by_key(|&i| a().all[i].time);
    v
}
/// Cria o álbum (nome único; "Álbum 2" etc. se já existir) e devolve o nome usado
pub fn criar(nome: &str) -> Option<String> {
    let base = nome.trim();
    if base.is_empty() {
        return None;
    }
    let mut n = base.to_string();
    let mut k = 2;
    while achar(&n).is_some() {
        n = format!("{base} {k}");
        k += 1;
    }
    al().lista.push((n.clone(), Vec::new()));
    salvar();
    Some(n)
}
pub fn adicionar(nome: &str, path: &str) {
    let Some(k) = achar(nome) else { return };
    if !al().lista[k].1.iter().any(|p| p == path) {
        al().lista[k].1.push(path.to_string());
        salvar();
    }
}
pub fn remover(nome: &str, path: &str) {
    let Some(k) = achar(nome) else { return };
    al().lista[k].1.retain(|p| p != path);
    salvar();
}
pub fn renomear(antigo: &str, novo: &str) -> bool {
    let novo = novo.trim();
    let Some(k) = achar(antigo) else { return false };
    if novo.is_empty() || novo == antigo || achar(novo).is_some() {
        return false;
    }
    al().lista[k].0 = novo.to_string();
    salvar();
    true
}
pub fn apagar(nome: &str) {
    al().lista.retain(|x| x.0 != nome);
    salvar();
}
/// Capa: a foto mais recente do álbum
fn capa(nome: &str) -> Option<usize> {
    itens(nome).last().copied()
}

/// Cartões dos álbuns: capa quadrada com o nome e a quantidade embaixo, como no Mac; devolve a altura usada
pub fn layout_cartoes(x0: f32, wd: f32, y0: f32) -> f32 {
    let gap = 18.0;
    let cols = (((wd + gap) / (170.0 + gap)) as i32).max(1);
    let cw = ((wd - (cols - 1) as f32 * gap) / cols as f32).min(240.0);
    let ch = cw + 44.0;
    let n = al().lista.len();
    let tb = a().tb;
    for k in 0..n {
        let (col, row) = (k as i32 % cols, k as i32 / cols);
        let x = x0 + col as f32 * (cw + gap);
        let y = y0 + 8.0 + row as f32 * (ch + gap);
        let nome = al().lista[k].0.clone();
        let count = itens(&nome).len();
        a().cells.push(Cell { idx: k, r: rf(x, tb + y, x + cw, tb + y + ch), card: 5, year: 0, ym: 0, count, capa: capa(&nome).unwrap_or(usize::MAX) });
    }
    let rows = (n as i32 + cols - 1) / cols;
    8.0 + rows as f32 * (ch + gap)
}
pub fn desenhar(c: &Cell, r: RectF, dark: bool, now: u64) {
    let Some((nome, _)) = al().lista.get(c.idx) else { return };
    let nome = nome.clone();
    cartao(&nome, c, r, dark, now);
}
/// Cartão quadrado com capa, nome e quantidade (Álbuns e Tipos de Mídia)
pub fn cartao(nome: &str, c: &Cell, r: RectF, dark: bool, now: u64) {
    let d = r.right - r.left;
    let q = rf(r.left, r.top, r.right, r.top + d);
    let bmp = (c.capa != usize::MAX).then(|| a().all[c.capa].path.clone()).and_then(|p| thumb_bmp(&format!("{BIG}{p}"), now).or_else(|| a().thumbs.get(&p).and_then(|t| t.bmp.clone())));
    unsafe {
        let rtt = app2d::rt();
        match &bmp {
            Some(b) => {
                let bs = b.GetSize();
                let k = (d / bs.width).max(d / bs.height);
                let (wd, hh) = (bs.width * k, bs.height * k);
                let (x0, y0) = (q.left + (d - wd) / 2.0, q.top + (d - hh) / 2.0);
                let bp = D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR };
                if let Ok(bb) = rtt.CreateBitmapBrush(b, Some(&bp), None) {
                    bb.SetTransform(&mat::mul(&mat::scale(k, k, 0.0, 0.0), &mat::trans(x0, y0)));
                    rtt.FillRoundedRectangle(&rr(q, 8.0, 8.0), &bb);
                }
            }
            None => {
                fill(q, if dark { rgb(48, 48, 50, 1.0) } else { rgb(232, 232, 235, 1.0) }, 8.0);
                text("\u{E8B7}", tf("albumicon"), q, if dark { rgb(120, 120, 125, 1.0) } else { rgb(170, 170, 175, 1.0) });
            }
        }
    }
    let text_c = if dark { rgb(245, 245, 247, 1.0) } else { rgb(29, 29, 31, 1.0) };
    let gray = if dark { rgb(152, 152, 157, 1.0) } else { rgb(134, 134, 139, 1.0) };
    text(nome, tf("aname"), rf(r.left, r.top + d + 6.0, r.right, r.top + d + 24.0), text_c);
    text(&c.count.to_string(), tf("small"), rf(r.left, r.top + d + 23.0, r.right, r.top + d + 40.0), gray);
}

/// Abre o álbum na grade
pub fn abrir(nome: &str) {
    a().view = V_ALBUNS;
    a().col.sub = Some(colecoes::Sub { titulo: nome.to_string(), itens: itens(nome), geo: None, pos: None, pessoa: None, album: Some(nome.to_string()), tipo: None });
    a().sel = -1;
    filter();
    a().scroll = scroll_start();
    invalidate();
}
/// O álbum aberto (se a grade for de um álbum)
pub fn aberto() -> Option<String> {
    a().col.sub.as_ref().and_then(|s| s.album.clone())
}
/// Depois de mudar o álbum aberto: a grade pega as fotos de agora
pub fn atualizar() {
    if let Some(n) = aberto() {
        let v = itens(&n);
        if let Some(s) = &mut a().col.sub {
            s.itens = v;
        }
        filter();
    }
    invalidate();
}

/// Pede o nome de um álbum novo num campo (na barra lateral, onde ele vai aparecer) e, se vier, põe a foto nele
pub fn pedir_novo(foto: Option<String>) {
    let n = al().lista.len() as f32;
    let r = if a().sb_hidden {
        rf(a().sb + 60.0, 8.0, a().sb + 320.0, 31.0)
    } else {
        let y = Y_ALBUNS + n * LINHA;
        rf(52.0, y - 12.0, a().sb - 14.0, y + 12.0)
    };
    field_open(r, &tr("Álbum sem Título"), 13.0, false, move |q, key| {
        if key == VK_ESCAPE.0 as i32 {
            return;
        }
        if let Some(nome) = criar(&q) {
            if let Some(p) = &foto {
                adicionar(&nome, p);
            }
        }
        invalidate();
    });
}
pub fn pedir_renomear(k: usize, r: RectF) {
    let Some(antigo) = al().lista.get(k).map(|x| x.0.clone()) else { return };
    field_open(r, &antigo.clone(), 13.0, false, move |q, key| {
        if key != VK_ESCAPE.0 as i32 && renomear(&antigo, &q) {
            if let Some(s) = &mut a().col.sub {
                if s.album.as_deref() == Some(antigo.as_str()) {
                    s.album = Some(q.trim().to_string());
                    s.titulo = q.trim().to_string();
                }
            }
        }
        invalidate();
    });
}
pub fn confirmar_apagar(k: usize) {
    let Some(nome) = al().lista.get(k).map(|x| x.0.clone()) else { return };
    let t = cf!(tr("Apagar o álbum “%s”? As fotos continuam na biblioteca."), nome.as_str());
    if message_box(&t, &tr("Fotos"), MB_YESNO | MB_ICONQUESTION) == IDYES {
        apagar(&nome);
        if aberto().as_deref() == Some(nome.as_str()) {
            a().col.sub = None;
            filter();
        }
        invalidate();
    }
}
