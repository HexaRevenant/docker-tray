//! Arranque con la sesión: la fuente de verdad es la unidad de systemd de
//! usuario `docker-tray.service`, así que no hay estado paralelo que mantener
//! sincronizado. Se lee y se escribe con `systemctl --user` y argv, nunca shell.

use std::process::Command;

pub const UNIT: &str = "docker-tray.service";

const SYSTEMCTL: &str = "systemctl";

/// `systemctl --user is-enabled` imprime el estado por stdout. Se interpreta por
/// texto y no por código de salida: `is-enabled` también devuelve distinto de
/// cero para `static` y `generated`. Conservador a propósito: sólo lo que
/// `systemctl enable` produce cuenta como activo.
pub fn parse_is_enabled(stdout: &str) -> bool {
    matches!(stdout.trim(), "enabled" | "enabled-runtime")
}

/// Estado real de la unidad. Cualquier fallo al lanzar `systemctl` se resuelve
/// como inactivo: el menú nunca miente en verde.
pub fn is_enabled() -> bool {
    // El código de salida no decide: `is-enabled` falla también para estados
    // inactivos que sí imprimen su nombre por stdout.
    match Command::new(SYSTEMCTL).args(["--user", "is-enabled", UNIT]).output() {
        Ok(out) => parse_is_enabled(&String::from_utf8_lossy(&out.stdout)),
        Err(_) => false,
    }
}

/// Ejecuta `enable` o `disable`. No arranca ni frena el servicio ahora: sólo
/// define qué pasa en el próximo inicio de sesión.
pub fn set_enabled(on: bool) -> Result<(), String> {
    let verb = if on { "enable" } else { "disable" };
    let out = Command::new(SYSTEMCTL).args(["--user", verb, UNIT]).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let first = stderr.lines().next().unwrap_or_default().trim();
    Err(if first.is_empty() {
        format!("systemctl --user {verb} {UNIT} fallo")
    } else {
        first.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lo que `systemctl enable` produce cuenta como activo.
    #[test]
    fn enabled_cuenta_como_activo() {
        assert!(parse_is_enabled("enabled"));
        assert!(parse_is_enabled("enabled-runtime"));
    }

    /// Los demás estados no garantizan que la app arranque al iniciar sesión.
    #[test]
    fn los_demas_estados_no_cuentan() {
        for state in ["disabled", "masked", "static", "generated", "indirect", "not-found"] {
            assert!(!parse_is_enabled(state), "{state} deberia contar como inactivo");
        }
    }

    /// Sin salida no hay evidencia de que vaya a arrancar.
    #[test]
    fn salida_vacia_cuenta_como_inactivo() {
        assert!(!parse_is_enabled(""));
        assert!(!parse_is_enabled("   \n"));
    }

    /// `systemctl` imprime el estado con un salto de línea final.
    #[test]
    fn acepta_el_salto_de_linea_final() {
        assert!(parse_is_enabled("enabled\n"));
        assert!(!parse_is_enabled("disabled\n"));
    }
}
