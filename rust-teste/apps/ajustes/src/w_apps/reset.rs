use std::sync::atomic::{AtomicBool, Ordering};

use comum::windows::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_ICONWARNING, MB_OK};
use comum::{app2d, tr};

use super::App;
use crate::modelo::Row;
use crate::paginas::{button, note};
use crate::w_comum::{confirma, ps_saida};

const RESETTING: &str = "Redefinindo o aplicativo…";
static BUSY: AtomicBool = AtomicBool::new(false);

fn reset(app: App) {
    if !confirma(
        "Redefinir aplicativo?",
        &format!(
            "{}\n\n{}",
            app.nome,
            tr("Os dados e as preferências deste aplicativo no usuário atual serão apagados.")
        ),
    ) {
        return;
    }
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    crate::rebuild();
    std::thread::spawn(move || {
        let package = app.pacote.replace('\'', "''");
        let script = format!(
            r#"
$ErrorActionPreference = 'Stop'
if (-not (Get-Command Reset-AppxPackage -ErrorAction SilentlyContinue)) {{ 'UNSUPPORTED'; return }}
$package = @(Get-AppxPackage -PackageTypeFilter Main -ErrorAction Stop | Where-Object {{
    $_.PackageFullName -ceq '{package}' -and -not $_.NonRemovable -and $_.SignatureKind -eq 'Store'
}})
if ($package.Count -ne 1) {{ 'MISSING'; return }}
Reset-AppxPackage -Package $package[0].PackageFullName -ErrorAction Stop | Out-Null
'DONE'
"#
        );
        let response = ps_saida(&script, 120_000);
        BUSY.store(false, Ordering::Release);
        crate::na_interface(Box::new(move || {
            let (message, style) = match response.as_deref().map(str::trim) {
                Some("DONE") => ("Aplicativo redefinido.", MB_ICONINFORMATION),
                Some("UNSUPPORTED") => (
                    "A redefinição não está disponível nesta versão do Windows.",
                    MB_ICONWARNING,
                ),
                Some("MISSING") => (
                    "O aplicativo mudou desde que a lista foi carregada.",
                    MB_ICONWARNING,
                ),
                _ => (
                    "Não foi possível confirmar a redefinição do aplicativo.",
                    MB_ICONWARNING,
                ),
            };
            app2d::message_box(&tr(message), &tr("Redefinir aplicativo"), MB_OK | style);
            crate::rebuild();
        }));
    });
}

pub(super) fn row(app: &App) -> Row {
    if BUSY.load(Ordering::Acquire) {
        return note(RESETTING);
    }
    let app = app.clone();
    button(
        "Redefinir aplicativo",
        "Redefinir…",
        move || reset(app.clone()),
        "",
    )
}
