use std::rc::Rc;

use crate::modelo::Page;
use crate::paginas::{button, g, g0, link, note, push_page, uri};
use comum::tr;

const TITLE: &str = "Configurações do Windows";

type Entry = (&'static str, &'static str);
type Category = (&'static str, &'static [Entry]);

const CATEGORIES: &[Category] = &[
    (
        "Sistema",
        &[
            ("Sobre", "about"),
            ("Telas", "display"),
            ("Várias telas e organização", "project"),
            ("Night Shift", "nightlight"),
            ("Gráficos", "display-advancedgraphics"),
            ("Som", "sound"),
            ("Mixer de volume", "apps-volume"),
            ("Notificações", "notifications"),
            ("Foco", "focus"),
            ("Energia e bateria", "powersleep"),
            ("Armazenamento", "storage"),
            ("Sensor de armazenamento", "storagesense"),
            ("Multitarefa", "multitasking"),
            ("Ativação", "activation"),
            ("Solução de problemas", "troubleshoot"),
            ("Transferir ou Redefinir", "recovery"),
            ("Área de trabalho remota", "remotedesktop"),
            ("Área de Transferência", "clipboard"),
            ("Para Desenvolvedores", "developers"),
        ],
    ),
    (
        "Bluetooth e dispositivos",
        &[
            ("Bluetooth", "bluetooth"),
            ("Todos os dispositivos", "connecteddevices"),
            ("Impressoras e Scanners", "printers"),
            ("Câmeras", "camera"),
            ("Mouse", "mousetouchpad"),
            ("Trackpad", "devices-touchpad"),
            ("Digitação", "typing"),
            ("Reprodução Automática", "autoplay"),
            ("Caneta e Windows Ink", "pen"),
            ("USB", "usb"),
            ("Celular", "mobile-devices"),
        ],
    ),
    (
        "Rede e internet",
        &[
            ("Rede", "network-status"),
            ("Wi-Fi", "network-wifi"),
            ("Redes Conhecidas", "network-wifisettings"),
            ("Ethernet", "network-ethernet"),
            ("VPN", "network-vpn"),
            ("Modo Avião", "network-airplanemode"),
            ("Compartilhamento de Internet", "network-mobilehotspot"),
            ("Proxies", "network-proxy"),
            ("Discagem e Celular", "network-cellular"),
            ("Uso de Dados", "datausage"),
            (
                "Configurações de Rede Avançadas",
                "network-advancedsettings",
            ),
        ],
    ),
    (
        "Personalização",
        &[
            ("Papel de Parede", "personalization-background"),
            ("Cores", "personalization-colors"),
            ("Temas", "themes"),
            ("Tela Bloqueada", "lockscreen"),
            ("Menu Iniciar", "start"),
            ("Barra de tarefas", "taskbar"),
            ("Fontes", "fonts"),
            ("Teclado de Toque", "personalization-touchkeyboard"),
            ("Iluminação Dinâmica", "personalization-lighting"),
        ],
    ),
    (
        "Aplicativos",
        &[
            ("Aplicativos Instalados", "installed-apps"),
            ("Recursos Opcionais", "optionalfeatures"),
            ("Aplicativos Padrão", "defaultapps"),
            ("Itens de Início", "startupapps"),
            ("Aplicativos para Sites", "appsforwebsites"),
            ("Mapas Offline", "maps"),
            ("Reprodução de Vídeo", "videoplayback"),
        ],
    ),
    (
        "Contas",
        &[
            ("Informações Pessoais", "yourinfo"),
            ("E-mail e Contas", "emailandaccounts"),
            ("Opções de Início de Sessão", "signinoptions"),
            ("Contas de Trabalho ou Escola", "workplace"),
            ("Usuários e Grupos", "otherusers"),
            ("Família", "family-group"),
            ("Backup do Windows", "backup"),
            ("Chaves-senha", "savedpasskeys"),
        ],
    ),
    (
        "Hora e idioma",
        &[
            ("Data e Hora", "dateandtime"),
            ("Idioma e Região", "regionlanguage"),
            ("Mais formatos", "regionformatting"),
            ("Teclado", "keyboard"),
            ("Fala", "speech"),
        ],
    ),
    (
        "Jogos",
        &[
            ("Modo de Jogo", "gaming-gamemode"),
            ("Barra de Jogo", "gaming-gamebar"),
            ("Capturas", "gaming-gamedvr"),
        ],
    ),
    (
        "Acessibilidade",
        &[
            ("Acessibilidade", "accessibility"),
            ("Tamanho do Texto", "easeofaccess-display"),
            ("Efeitos Visuais", "easeofaccess-visualeffects"),
            ("Filtros de Cor", "easeofaccess-colorfilter"),
            ("Alto Contraste", "easeofaccess-highcontrast"),
            ("Lupa", "easeofaccess-magnifier"),
            ("Narrador", "easeofaccess-narrator"),
            ("Áudio", "easeofaccess-audio"),
            ("Legendas", "easeofaccess-closedcaptioning"),
            ("Teclado", "easeofaccess-keyboard"),
            ("Ponteiro do Mouse", "easeofaccess-mousepointer"),
            ("Reconhecimento de Fala", "easeofaccess-speechrecognition"),
        ],
    ),
    (
        "Privacidade e Segurança",
        &[
            ("Segurança do Windows", "windowsdefender"),
            ("Criptografia do Dispositivo", "deviceencryption"),
            ("Localização", "privacy-location"),
            ("Câmera", "privacy-webcam"),
            ("Microfone", "privacy-microphone"),
            ("Notificações", "privacy-notifications"),
            ("Dados de Diagnóstico", "privacy-feedback"),
            ("Histórico de Atividades", "privacy-activityhistory"),
            ("Permissões de Pesquisa", "search-permissions"),
            ("Pesquisa no Windows (Indexação)", "cortana-windowssearch"),
            ("Encontrar Meu Dispositivo", "findmydevice"),
        ],
    ),
    (
        "Windows Update",
        &[
            ("Windows Update", "windowsupdate"),
            ("Histórico de Atualizações", "windowsupdate-history"),
            ("Opções Avançadas", "windowsupdate-options"),
            ("Atualizações Opcionais", "windowsupdate-optionalupdates"),
            ("Otimização de Entrega", "delivery-optimization"),
            ("Programa Windows Insider", "windowsinsider"),
        ],
    ),
];

fn category(entries: &'static [Entry]) -> Page {
    let rows = entries
        .iter()
        .map(|(label, path)| uri(label, &format!("ms-settings:{path}"), 0, 0))
        .collect();
    Page {
        groups: vec![g0(rows)],
        ..Default::default()
    }
}

pub fn page() -> Page {
    let entries = CATEGORIES
        .iter()
        .map(|&(label, settings)| {
            link(
                label,
                move || crate::push(label, Rc::new(move || category(settings))),
                0,
                0,
            )
        })
        .collect();
    let search = button(
        "Pesquisar nas Configurações do Windows",
        "Buscar",
        || {
            crate::ask_text(
                &tr("Pesquisar nas Configurações do Windows"),
                "",
                &tr("Buscar"),
                false,
                Rc::new(|query| {
                    let query = query.trim().to_lowercase();
                    if !query.is_empty() {
                        crate::push(
                            "Resultados da Pesquisa",
                            Rc::new(move || search_results(&query)),
                        );
                    }
                }),
                "",
            );
        },
        "",
    );
    Page {
        groups: vec![g0(vec![search]), g0(entries)],
        ..Default::default()
    }
}

fn search_results(query: &str) -> Page {
    let mut groups = Vec::new();
    for &(section, entries) in CATEGORIES {
        let rows: Vec<_> = entries
            .iter()
            .filter(|(label, path)| {
                label.to_lowercase().contains(query)
                    || tr(label).to_lowercase().contains(query)
                    || path.contains(query)
            })
            .map(|(label, path)| uri(label, &format!("ms-settings:{path}"), 0, 0))
            .collect();
        if !rows.is_empty() {
            groups.push(g(rows, section, ""));
        }
    }
    if groups.is_empty() {
        groups.push(g0(vec![note("Nenhum resultado")]));
    }
    Page {
        groups,
        ..Default::default()
    }
}

pub fn open() {
    push_page(TITLE, page);
}
