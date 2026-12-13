//! Plantillas y nota diaria.
//!
//! Una plantilla es una nota normal dentro de la carpeta de plantillas
//! (por defecto `Plantillas/`). Al usarla se sustituyen estas variables:
//! `{{title}}`, `{{date}}` (2026-12-12), `{{time}}` (21:30),
//! `{{datetime}}`, `{{weekday}}` (sábado) y `{{date:FORMATO}}` con el formato
//! de chrono (`%d/%m/%Y`…).

use std::path::Path;

use chrono::{DateTime, Datelike, Local};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::{fs, paths};

pub const DEFAULT_TEMPLATES: &str = "Plantillas";
pub const DEFAULT_DAILY: &str = "Diario";

/// Ajustes de NodeX guardados en la configuración común.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct NodexSettings {
    pub templates_dir: String,
    pub daily_dir: String,
    /// Ruta de la plantilla de la nota diaria; vacía = ninguna.
    pub daily_template: String,
}

impl NodexSettings {
    pub fn from_config(c: &Config) -> Self {
        Self {
            templates_dir: c.templates_dir.clone().unwrap_or_else(|| DEFAULT_TEMPLATES.into()),
            daily_dir: c.daily_dir.clone().unwrap_or_else(|| DEFAULT_DAILY.into()),
            daily_template: c.daily_template.clone().unwrap_or_default(),
        }
    }

    /// Valida y guarda en `c`. Las carpetas deben ser rutas relativas válidas.
    pub fn apply(&self, c: &mut Config) -> AppResult<()> {
        let clean = |s: &str, what: &str| -> AppResult<String> {
            let s = s.trim().trim_matches('/').replace('\\', "/");
            if s.split('/').any(|p| p == ".." || p.starts_with('.')) || s.contains(':') {
                return Err(AppError::InvalidInput(format!("La carpeta de {what} no es válida")));
            }
            Ok(s)
        };
        let t = clean(&self.templates_dir, "plantillas")?;
        let d = clean(&self.daily_dir, "notas diarias")?;
        c.templates_dir = Some(if t.is_empty() { DEFAULT_TEMPLATES.into() } else { t });
        c.daily_dir = Some(d);
        let tpl = self.daily_template.trim().trim_matches('/').to_string();
        c.daily_template = (!tpl.is_empty()).then_some(tpl);
        Ok(())
    }
}

/// Una plantilla disponible.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct Template {
    pub path: String,
    pub name: String,
}

/// Plantillas de la carpeta configurada (vacía si no existe).
pub fn list(root: &Path, dir: &str) -> Vec<Template> {
    let mut out = Vec::new();
    let Ok(base) = paths::resolve(root, dir) else { return out };
    walk(root, &base, &mut out);
    out.sort_by_key(|t| t.name.to_lowercase());
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<Template>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if p.is_dir() {
            walk(root, &p, out);
        } else if paths::is_note(&p) {
            let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            out.push(Template { path: paths::relative(root, &p), name });
        }
    }
}

/// Sustituye las variables de una plantilla.
pub fn render(template: &str, title: &str, now: DateTime<Local>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let Some(j) = after.find("}}") else {
            out.push_str(&rest[i..]);
            return out;
        };
        let var = after[..j].trim();
        match value(var, title, now) {
            Some(v) => out.push_str(&v),
            None => out.push_str(&rest[i..i + 2 + j + 2]),
        }
        rest = &after[j + 2..];
    }
    out.push_str(rest);
    out
}

fn value(var: &str, title: &str, now: DateTime<Local>) -> Option<String> {
    Some(match var {
        "title" | "titulo" | "título" => title.to_string(),
        "date" | "fecha" => now.format("%Y-%m-%d").to_string(),
        "time" | "hora" => now.format("%H:%M").to_string(),
        "datetime" => now.format("%Y-%m-%d %H:%M").to_string(),
        "weekday" | "dia" | "día" => WEEKDAYS[now.weekday().num_days_from_monday() as usize].to_string(),
        v => {
            let fmt = v.strip_prefix("date:").or_else(|| v.strip_prefix("fecha:"))?;
            // Un formato inválido de chrono haría fallar el Display: se comprueba antes.
            let items: Vec<_> = chrono::format::StrftimeItems::new(fmt).collect();
            if items.iter().any(|i| matches!(i, chrono::format::Item::Error)) {
                return None;
            }
            now.format_with_items(items.into_iter()).to_string()
        }
    })
}

const WEEKDAYS: [&str; 7] = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];

/// Crea una nota (opcionalmente desde una plantilla) y devuelve su ruta.
pub fn create(root: &Path, dir: &str, name: Option<&str>, template: Option<&str>) -> AppResult<String> {
    let content = match template.filter(|t| !t.trim().is_empty()) {
        Some(t) => {
            let tpl = fs::read_note(root, t)?.content;
            let title = name.map(str::trim).filter(|n| !n.is_empty()).unwrap_or("Sin título");
            render(&tpl, title, Local::now())
        }
        None => String::new(),
    };
    fs::create_note(root, dir, name, &content)
}

/// Nota diaria de hoy: la abre si existe o la crea (con su plantilla).
pub fn daily(root: &Path, settings: &NodexSettings) -> AppResult<String> {
    let now = Local::now();
    let name = now.format("%Y-%m-%d").to_string();
    let dir = settings.daily_dir.trim_matches('/');
    let rel = paths::join(dir, &format!("{name}.md"));
    if paths::resolve(root, &rel)?.is_file() {
        return Ok(rel);
    }
    let folder = paths::resolve(root, dir)?;
    std::fs::create_dir_all(&folder).map_err(|e| AppError::Internal(format!("No se pudo crear la carpeta del diario: {e}")))?;
    let content = if settings.daily_template.is_empty() {
        format!("# {}, {}\n\n", capitalize(WEEKDAYS[now.weekday().num_days_from_monday() as usize]), now.format("%d/%m/%Y"))
    } else {
        render(&fs::read_note(root, &settings.daily_template)?.content, &name, now)
    };
    match fs::create_note(root, dir, Some(&name), &content) {
        // Otra app la creó a la vez: vale la que hay.
        Err(AppError::Conflict(_)) => Ok(rel),
        r => r,
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn renders_variables() {
        let now = Local.with_ymd_and_hms(2026, 12, 12, 21, 5, 0).unwrap();
        let r = render("# {{title}}\n{{date}} {{time}} · {{weekday}} · {{date:%d/%m}} · {{nada}} · {{date:%Q}} · {{abierta", "Idea", now);
        assert_eq!(r, "# Idea\n2026-12-12 21:05 · sábado · 12/12 · {{nada}} · {{date:%Q}} · {{abierta");
    }

    #[test]
    fn templates_and_daily_note() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("Plantillas")).unwrap();
        std::fs::write(d.path().join("Plantillas/Reunión.md"), "# {{title}}\n\nFecha: {{date}}").unwrap();
        let t = list(d.path(), "Plantillas");
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].name, "Reunión");
        let p = create(d.path(), "", Some("Con Ana"), Some(&t[0].path)).unwrap();
        let text = std::fs::read_to_string(d.path().join(&p)).unwrap();
        assert!(text.starts_with("# Con Ana\n\nFecha: 20"));

        let s = NodexSettings { templates_dir: "Plantillas".into(), daily_dir: "Diario".into(), daily_template: String::new() };
        let a = daily(d.path(), &s).unwrap();
        assert!(a.starts_with("Diario/") && d.path().join(&a).is_file());
        assert_eq!(daily(d.path(), &s).unwrap(), a, "la segunda vez abre la misma");
    }

    #[test]
    fn settings_reject_bad_folders() {
        let mut c = Config::default();
        let bad = NodexSettings { templates_dir: "../fuera".into(), daily_dir: "Diario".into(), daily_template: String::new() };
        assert!(bad.apply(&mut c).is_err());
        let ok = NodexSettings { templates_dir: "/Mis plantillas/".into(), daily_dir: "".into(), daily_template: "".into() };
        ok.apply(&mut c).unwrap();
        assert_eq!(c.templates_dir.as_deref(), Some("Mis plantillas"));
        assert_eq!(NodexSettings::from_config(&c).daily_dir, "");
    }
}
