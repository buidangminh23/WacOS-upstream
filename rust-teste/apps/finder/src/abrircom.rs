//! "Sempre Abrir Com" (issue #478): o app escolhido para uma extensão no Finder fica guardado pelo próprio WacOS
//! (%APPDATA%\Shell\abrir-com.txt, uma linha por extensão: ".mp4<TAB>nome do app no Windows") e vale em todo duplo
//! clique no Finder, sem depender do "Sempre" do Windows (que não ficava valendo para quem relatou).
use comum::file_associations;
use comum::windows::Win32::Foundation::HWND;
use comum::windows::Win32::System::Com::IDataObject;
use comum::windows::Win32::UI::Shell::IAssocHandler;

pub fn escolhido(ext: &str) -> Option<String> {
    file_associations::selection(ext).ok().flatten()
}

pub fn guardar(ext: &str, nome: &str) {
    let _ = file_associations::set_selection(ext, Some(nome));
}

pub fn esquecer(ext: &str) {
    let _ = file_associations::set_selection(ext, None);
}

pub fn nome_de(handler: &IAssocHandler) -> String {
    file_associations::handler_id(handler).unwrap_or_default()
}

pub fn abrir(owner: HWND, path: &str, ext: &str) -> bool {
    let Some(selected) = escolhido(ext) else {
        return false;
    };
    let Ok(handlers) = file_associations::handlers(ext) else {
        return false;
    };
    for handler in handlers {
        if file_associations::handler_id(&handler)
            .is_some_and(|id| id.eq_ignore_ascii_case(&selected))
        {
            return crate::shellmenu::get_ui_object::<IDataObject>(owner, &[path.to_owned()])
                .is_ok_and(|file| unsafe { handler.Invoke(&file).is_ok() });
        }
    }
    false
}
