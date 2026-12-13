//! docker-tray — contenedores de Docker en la barra superior de GNOME.
//!
//! Publica un StatusNotifierItem (`org.kde.StatusNotifierItem`) con un DBusMenu;
//! la extensión `ubuntu-appindicators@ubuntu.com` del shell lo dibuja en la barra
//! y abre el menú. Es un proceso normal: no carga código dentro de gnome-shell,
//! así que se puede reiniciar sin cerrar sesión.
//!
//! Todo se ejecuta con argv (nunca con shell): un nombre de contenedor no puede
//! inyectar comandos.
//!
//! Ojo con `Handle::update()`: reconstruye el menú y re-keyea los ids del
//! DBusMenu. Si se llamara en cada refresco, el cliente (el shell) quedaría con
//! ids viejos y un clic en "Detener" caería en otro ítem. Por eso el refresco es
//! sólo cuando cambia la firma del contenido.

mod autostart;
mod docker;

use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::Duration;

use ksni::menu::{CheckmarkItem, MenuItem, StandardItem, SubMenu};
use ksni::{ToolTip, Tray, TrayService};

use docker::{parse_list, resolve_docker_path_real, sort_containers, status_glyph, Container};

const REFRESH: Duration = Duration::from_secs(5);
const ICON_NAME: &str = "docker-tray";

struct DockerTray {
    docker: Option<String>,
    containers: Vec<Container>,
    error: String,
    autostart: bool,
}

/// Estado tal como se muestra en el menú.
struct Snapshot {
    containers: Vec<Container>,
    error: String,
    autostart: bool,
}

impl Snapshot {
    /// Firma estable: dos refrescos con la misma firma producen el mismo menú.
    /// El texto de estado se compara sin dígitos para no re-keyear los ids cada
    /// vez que Docker cambia "Up 1 minute" por "Up 2 minutes".
    fn signature(&self) -> String {
        // El arranque con la sesión entra en la firma: si alguien lo apaga por
        // fuera del tray (`systemctl --user disable docker-tray`), el menú se
        // reconstruye solo en el próximo refresco.
        let mut signature = format!("{}|{}", self.error, self.autostart);
        for c in &self.containers {
            signature.push_str(&format!(
                "|{}:{}:{}:{}:{}",
                c.name,
                c.state,
                c.project,
                c.image,
                digits_stripped(&c.status)
            ));
        }
        signature
    }
}

fn digits_stripped(text: &str) -> String {
    text.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect()
}

fn docker_bin() -> Option<String> {
    resolve_docker_path_real()
}

fn run_docker(bin: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(bin).args(args).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(stderr
            .lines()
            .next()
            .unwrap_or("docker devolvio un error")
            .to_string())
    }
}

fn poll() -> Snapshot {
    let autostart = autostart::is_enabled();
    let Some(bin) = docker_bin() else {
        return Snapshot {
            containers: Vec::new(),
            error: "no se encontro el binario docker".into(),
            autostart,
        };
    };
    match run_docker(&bin, &["ps", "-a", "--format", "{{json .}}"]) {
        Ok(stdout) => Snapshot {
            containers: sort_containers(parse_list(&stdout)),
            error: String::new(),
            autostart,
        },
        Err(error) => Snapshot {
            containers: Vec::new(),
            error,
            autostart,
        },
    }
}

impl DockerTray {
    fn new(docker: Option<String>, snapshot: Snapshot) -> Self {
        Self {
            docker,
            containers: snapshot.containers,
            error: snapshot.error,
            autostart: snapshot.autostart,
        }
    }

    fn apply(&mut self, snapshot: Snapshot) {
        self.containers = snapshot.containers;
        self.error = snapshot.error;
        self.autostart = snapshot.autostart;
    }

    /// `docker start` de una VM tarda segundos: si corriera en el hilo del DBus
    /// el menú quedaría congelado, así que se lanza aparte y el refresco
    /// periódico trae el estado nuevo.
    fn act(&self, verb: &'static str, name: String) {
        let Some(docker) = self.docker.clone() else {
            return;
        };
        eprintln!("accion: {verb} {name}");
        thread::spawn(move || {
            let out = Command::new(docker).arg(verb).arg(&name).output();
            eprintln!("resultado: {verb} {name} -> {:?}", out.map(|o| o.status.success()));
        });
    }

    /// El `systemctl` va aparte: bloquear el hilo del DBus congelaría el menú.
    /// No se toca `autostart` acá. Marcarlo optimista obligaría a reconstruir el
    /// menú para corregirlo si el comando falla, y una reconstrucción sin cambio
    /// de contenido re-keyea los ids del DBusMenu: un clic con el menú abierto
    /// caería en otro contenedor. El checkmark se mueve solo cuando el próximo
    /// refresco lee el estado real, que ya forma parte de la firma.
    fn toggle_autostart(&mut self) {
        let on = !self.autostart;
        let verb = if on { "enable" } else { "disable" };
        eprintln!("accion: autostart {verb}");
        thread::spawn(move || {
            eprintln!(
                "resultado: autostart {verb} -> {:?}",
                autostart::set_enabled(on)
            );
        });
    }

    fn summary(&self) -> String {
        let running = self.containers.iter().filter(|c| c.state == "running").count();
        format!("{running} corriendo · {} en total", self.containers.len())
    }

    fn action(&self, label: &str, verb: &'static str, name: &str, enabled: bool) -> MenuItem<Self> {
        let name = name.to_string();
        MenuItem::Standard(StandardItem {
            label: label.into(),
            enabled,
            activate: Box::new(move |tray: &mut DockerTray| tray.act(verb, name.clone())),
            ..Default::default()
        })
    }

    fn info(label: String) -> MenuItem<Self> {
        MenuItem::Standard(StandardItem {
            label,
            enabled: false,
            ..Default::default()
        })
    }

    fn container_item(&self, container: &Container) -> MenuItem<Self> {
        let mut submenu = vec![
            self.action("Iniciar", "start", &container.name, container.state != "running"),
            self.action(
                "Detener",
                "stop",
                &container.name,
                matches!(container.state.as_str(), "running" | "paused"),
            ),
            self.action("Reiniciar", "restart", &container.name, container.state == "running"),
            MenuItem::Separator,
            Self::info(if container.project.is_empty() {
                container.state.clone()
            } else {
                format!("{} · {}", container.state, container.project)
            }),
        ];
        if !container.status.is_empty() {
            submenu.push(Self::info(container.status.clone()));
        }
        if !container.image.is_empty() {
            submenu.push(Self::info(container.image.clone()));
        }

        MenuItem::SubMenu(SubMenu {
            label: format!("{}  {}", status_glyph(&container.state), container.name),
            submenu,
            ..Default::default()
        })
    }
}

impl Tray for DockerTray {
    fn id(&self) -> String {
        "docker-tray".into()
    }

    fn title(&self) -> String {
        "Docker".into()
    }

    fn icon_name(&self) -> String {
        if icon_installed() {
            ICON_NAME.into()
        } else {
            "application-x-executable".into()
        }
    }

    fn icon_theme_path(&self) -> String {
        icons_root()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "Docker".into(),
            description: self.summary(),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let mut menu = vec![Self::info(self.summary())];

        if !self.error.is_empty() {
            menu.push(Self::info(self.error.clone()));
        } else if self.containers.is_empty() {
            menu.push(Self::info("No hay contenedores".into()));
        }

        for container in &self.containers {
            menu.push(self.container_item(container));
        }

        menu.push(MenuItem::Separator);
        menu.push(MenuItem::Checkmark(CheckmarkItem {
            label: "Autoiniciar con la sesión".into(),
            checked: self.autostart,
            activate: Box::new(|tray: &mut DockerTray| tray.toggle_autostart()),
            ..Default::default()
        }));
        menu.push(MenuItem::Standard(StandardItem {
            label: "Actualizar".into(),
            activate: Box::new(|tray: &mut DockerTray| tray.apply(poll())),
            ..Default::default()
        }));

        menu
    }
}

fn icons_root() -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    format!("{home}/.local/share/icons")
}

fn icon_installed() -> bool {
    Path::new(&format!("{}/hicolor/48x48/apps/{ICON_NAME}.png", icons_root())).is_file()
}

fn main() {
    let initial = poll();
    let mut signature = initial.signature();
    let service = TrayService::new(DockerTray::new(docker_bin(), initial));
    let handle = service.handle();
    service.spawn();

    loop {
        thread::sleep(REFRESH);
        let fresh = poll();
        let fresh_signature = fresh.signature();
        if fresh_signature == signature {
            continue;
        }
        signature = fresh_signature;
        handle.update(|tray: &mut DockerTray| tray.apply(fresh));
    }
}

// Los tests de acá cubren sólo la firma: es lo que decide si el menú se
// reconstruye y re-keyea los ids del DBusMenu, la trampa documentada arriba.
#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(autostart: bool) -> Snapshot {
        Snapshot {
            containers: Vec::new(),
            error: String::new(),
            autostart,
        }
    }

    #[test]
    fn la_firma_distingue_el_arranque_con_la_sesion() {
        assert_ne!(snapshot(true).signature(), snapshot(false).signature());
        assert_eq!(snapshot(true).signature(), snapshot(true).signature());
    }
}
