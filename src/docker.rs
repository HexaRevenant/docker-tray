//! Lógica pura sobre el CLI de docker: sin tray, sin DBus, sin estado global.
//! Todo lo de acá se testea con `cargo test` sin sesión gráfica.

use std::path::Path;

pub const DOCKER_CANDIDATES: [&str; 3] = [
    "/usr/bin/docker",
    "/usr/local/bin/docker",
    "/home/linuxbrew/.linuxbrew/bin/docker",
];

const KNOWN_STATES: [&str; 6] = ["running", "paused", "restarting", "created", "exited", "dead"];

const STATE_RANK: [(&str, u8); 7] = [
    ("running", 0),
    ("restarting", 1),
    ("paused", 2),
    ("created", 3),
    ("exited", 4),
    ("dead", 5),
    ("unknown", 6),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub status: String,
    pub project: String,
}

/// `docker ps -a --format '{{json .}}'` emite un JSON por línea. Una línea
/// corrupta se descarta: se muestra el resto en vez de quedar sin menú.
pub fn parse_list(stdout: &str) -> Vec<Container> {
    let mut out = Vec::new();
    for line in stdout.lines() {
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        let Ok(raw) = serde_json::from_str::<serde_json::Value>(text) else {
            continue;
        };
        let field = |key: &str| {
            raw.get(key)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string()
        };

        let name = match field("Names") {
            names if !names.is_empty() => names,
            _ => field("ID"),
        };
        if name.is_empty() {
            continue;
        }

        out.push(Container {
            id: field("ID"),
            name,
            image: field("Image"),
            state: normalize_state(raw.get("State").and_then(|v| v.as_str())).to_string(),
            status: field("Status"),
            project: project_of(&field("Labels")),
        });
    }
    out
}

fn project_of(labels: &str) -> String {
    const KEY: &str = "com.docker.compose.project=";
    labels
        .split(',')
        .find_map(|label| label.strip_prefix(KEY))
        .unwrap_or("")
        .to_string()
}

/// Prioridad de estado y, dentro del mismo estado, nombre sin mayúsculas.
pub fn sort_containers(list: Vec<Container>) -> Vec<Container> {
    let mut list = list;
    list.sort_by(|a, b| {
        rank(&a.state)
            .cmp(&rank(&b.state))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    list
}

fn rank(state: &str) -> u8 {
    STATE_RANK
        .iter()
        .find(|(known, _)| *known == state)
        .map(|(_, rank)| *rank)
        .unwrap_or(6)
}

pub fn normalize_state(state: Option<&str>) -> &'static str {
    let candidate = state.unwrap_or("").trim().to_lowercase();
    KNOWN_STATES
        .iter()
        .find(|known| **known == candidate)
        .copied()
        .unwrap_or("unknown")
}

/// Glifo que se muestra delante del nombre.
pub fn status_glyph(state: &str) -> &'static str {
    match state {
        "running" => "\u{25CF}",    // ●
        "restarting" => "\u{21BB}", // ↻
        "paused" => "\u{2016}",     // ‖
        "created" | "exited" => "\u{25CB}", // ○
        "dead" => "\u{2715}",       // ✕
        _ => "\u{25CC}",            // ◌
    }
}

/// `probe` se inyecta para no depender del sistema en los tests.
pub fn resolve_docker_path(probe: impl Fn(&str) -> bool) -> Option<String> {
    DOCKER_CANDIDATES
        .iter()
        .find(|candidate| probe(candidate))
        .map(|candidate| candidate.to_string())
}

/// Variante real: sólo acepta ejecutables existentes.
pub fn resolve_docker_path_real() -> Option<String> {
    resolve_docker_path(|p| Path::new(p).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(name: &str, state: &str) -> Container {
        Container {
            id: format!("id-{name}"),
            name: name.to_string(),
            image: "img".to_string(),
            state: normalize_state(Some(state)).to_string(),
            status: String::new(),
            project: String::new(),
        }
    }

    const TWO: &str = concat!(
        r#"{"ID":"a1","Names":"windows5","Image":"dockurr/windows","State":"running","Status":"Up 2 hours"}"#,
        "\n",
        r#"{"ID":"b2","Names":"pg","Image":"postgres:16","State":"exited","Status":"Exited (0) 3 days ago"}"#,
    );

    #[test]
    fn parsea_dos_lineas_con_orden_y_campos() {
        let list = parse_list(TWO);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "windows5");
        assert_eq!(list[0].state, "running");
        assert_eq!(list[0].image, "dockurr/windows");
        assert_eq!(list[0].status, "Up 2 hours");
        assert_eq!(list[1].name, "pg");
        assert_eq!(list[1].state, "exited");
    }

    #[test]
    fn ignora_lineas_vacias_y_espacios() {
        let stdout = format!("\n{TWO}\n   \n");
        assert_eq!(parse_list(&stdout).len(), 2);
        assert!(parse_list("").is_empty());
    }

    #[test]
    fn linea_corrupta_no_rompe_el_resto() {
        let stdout = "{\"Names\":\"ok\",\"State\":\"running\"}\n{no-json\n";
        let list = parse_list(stdout);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "ok");
    }

    #[test]
    fn sin_names_usa_el_id() {
        let list = parse_list(r#"{"ID":"deadbeef","State":"exited"}"#);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "deadbeef");
    }

    #[test]
    fn extrae_el_proyecto_de_compose() {
        let line = r#"{"ID":"x","Names":"w","State":"running","Labels":"a=1,com.docker.compose.project=windows5,b=2"}"#;
        assert_eq!(parse_list(line)[0].project, "windows5");
    }

    #[test]
    fn estados_conocidos_y_desconocidos() {
        for s in KNOWN_STATES {
            assert_eq!(normalize_state(Some(s)), s);
        }
        assert_eq!(normalize_state(Some("weird")), "unknown");
        assert_eq!(normalize_state(None), "unknown");
        assert_eq!(normalize_state(Some("  RUNNING ")), "running");
    }

    #[test]
    fn cada_estado_tiene_glifo() {
        for s in KNOWN_STATES.iter().chain(["unknown"].iter()) {
            assert!(!status_glyph(s).is_empty(), "sin glifo para {s}");
        }
    }

    #[test]
    fn ordena_por_estado_y_nombre() {
        let list = vec![
            c("zeta", "exited"),
            c("Beta", "exited"),
            c("pg", "running"),
            c("alfa", "paused"),
        ];
        let names: Vec<_> = sort_containers(list).into_iter().map(|c| c.name).collect();
        assert_eq!(names, vec!["pg", "alfa", "Beta", "zeta"]);
    }

    #[test]
    fn resuelve_el_binario_por_prioridad() {
        assert_eq!(
            resolve_docker_path(|p| p == "/usr/bin/docker").as_deref(),
            Some("/usr/bin/docker")
        );
        assert_eq!(
            resolve_docker_path(|p| p == "/home/linuxbrew/.linuxbrew/bin/docker").as_deref(),
            Some("/home/linuxbrew/.linuxbrew/bin/docker")
        );
        assert_eq!(resolve_docker_path(|_| false), None);
    }
}
