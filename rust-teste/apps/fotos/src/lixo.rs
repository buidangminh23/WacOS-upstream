//! Apagados Recentemente do Fotos, como "Apagados Recentemente" do Fotos do Mac: as fotos e vídeos da biblioteca que
//! estão na Lixeira do Windows (Mover para o Lixo manda para lá). Lê os $I de X:\$Recycle.Bin\<SID> de cada disco da
//! biblioteca (o caminho original e a hora em que foi apagado); o $R ao lado é o arquivo. Recuperar põe o $R de volta
//! no lugar (como o Restaurar do Explorer); Apagar Imediatamente apaga o $R e o $I, depois de perguntar.

use super::*;

pub const V_APAGADOS: i32 = 10;

/// Itens da Lixeira que vieram das pastas da biblioteca (o `path` é o $R; `lixo` é o caminho original)
pub fn ler(pastas: &[String]) -> Vec<ItemF> {
    let mut out = Vec::new();
    let raizes: Vec<String> = pastas.iter().map(|p| p.to_lowercase().trim_end_matches('\\').to_string() + "\\").collect();
    let mut discos: Vec<String> = pastas.iter().filter_map(|p| p.get(..2).map(|d| d.to_uppercase())).filter(|d| d.ends_with(':')).collect();
    discos.sort();
    discos.dedup();
    for d in discos {
        let Ok(sids) = std::fs::read_dir(format!("{d}\\$Recycle.Bin")) else { continue };
        for sid in sids.flatten() {
            let Ok(rd) = std::fs::read_dir(sid.path()) else { continue };
            for e in rd.flatten() {
                let nome = e.file_name().to_string_lossy().into_owned();
                let Some(resto) = nome.strip_prefix("$I") else { continue };
                let Ok(b) = std::fs::read(e.path()) else { continue };
                let Some((orig, quando)) = info(&b) else { continue };
                let r = sid.path().join(format!("$R{resto}"));
                if !r.is_file() {
                    continue;
                }
                let x = ext(&orig);
                let (img, vid) = (is_img(&x), is_vid(&x));
                if !(img || vid) || !raizes.iter().any(|rz| orig.to_lowercase().starts_with(rz)) {
                    continue;
                }
                out.push(ItemF { path: r.to_string_lossy().into_owned(), time: quando, video: vid, shot: false, live: false, lixo: Some(orig) });
            }
        }
    }
    out
}
/// (caminho original, hora em que foi apagado) de um $I (versão 1: caminho de 260 caracteres; 2: com o tamanho)
fn info(b: &[u8]) -> Option<(String, u64)> {
    let ver = u64::from_le_bytes(b.get(0..8)?.try_into().ok()?);
    let quando = u64::from_le_bytes(b.get(16..24)?.try_into().ok()?);
    let w: Vec<u16> = match ver {
        1 => b.get(24..24 + 520)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect(),
        2 => {
            let n = u32::from_le_bytes(b.get(24..28)?.try_into().ok()?) as usize;
            b.get(28..28 + n * 2)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect()
        }
        _ => return None,
    };
    let s = String::from_utf16_lossy(&w).trim_end_matches('\0').to_string();
    (!s.is_empty()).then_some((s, quando))
}
fn par_i(r: &str) -> std::path::PathBuf {
    let p = std::path::Path::new(r);
    let nome = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    p.with_file_name(nome.replacen("$R", "$I", 1))
}

/// Põe o arquivo de volta onde estava (com " (2)" etc. se o nome já existir)
pub fn recuperar(i: &ItemF) -> bool {
    let Some(orig) = &i.lixo else { return false };
    let mut dest = std::path::PathBuf::from(orig);
    if let Some(d) = dest.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let mut k = 2;
    while dest.exists() {
        let p = std::path::Path::new(orig);
        let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let x = p.extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
        dest = p.with_file_name(format!("{stem} ({k}){x}"));
        k += 1;
    }
    if std::fs::rename(&i.path, &dest).is_err() {
        return false;
    }
    let _ = std::fs::remove_file(par_i(&i.path));
    true
}
fn apagar_ja(i: &ItemF) -> bool {
    if std::fs::remove_file(&i.path).is_err() {
        return false;
    }
    let _ = std::fs::remove_file(par_i(&i.path));
    true
}

fn depois() {
    a().sel = -1;
    a().recarga = true;
    a().scanning = true;
    scan();
    invalidate();
}
pub fn recuperar_sel() {
    let Some(i) = sel_item() else { return };
    if recuperar(&i) {
        depois();
    }
}
pub fn apagar_sel() {
    let Some(i) = sel_item() else { return };
    if message_box(&tr("Apagar esta foto para sempre? Não dá para desfazer."), &tr("Fotos"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES && apagar_ja(&i) {
        depois();
    }
}
pub fn recuperar_tudo() {
    let v: Vec<ItemF> = a().all.iter().filter(|i| i.lixo.is_some()).cloned().collect();
    if v.iter().fold(false, |m, i| recuperar(i) || m) {
        depois();
    }
}
pub fn apagar_tudo() {
    let v: Vec<ItemF> = a().all.iter().filter(|i| i.lixo.is_some()).cloned().collect();
    if v.is_empty() {
        return;
    }
    let t = cf!(tr("Apagar os %d itens para sempre? Não dá para desfazer."), v.len() as i32);
    if message_box(&t, &tr("Fotos"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES && v.iter().fold(false, |m, i| apagar_ja(i) || m) {
        depois();
    }
}
fn sel_item() -> Option<ItemF> {
    let k = *a().shown.get(usize::try_from(a().sel).ok()?)?;
    let i = a().all.get(k)?.clone();
    i.lixo.is_some().then_some(i)
}
