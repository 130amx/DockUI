//! Temas de los chats: NodeX detecta de qué habla cada conversación (Docker,
//! Spotify, Python…) y la enlaza con una nota por tema en `Chats/Temas`.
//! Así el grafo agrupa los chats por lo que tratan, no solo por su origen.
//!
//! La lista de temas y sus palabras clave vive en `.nodex/temas.json`: se crea
//! con unos temas de partida la primera vez y se puede editar a mano.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::paths::META_DIR;

/// Carpeta de las notas de tema (generadas).
pub const TOPICS_DIR: &str = "Chats/Temas";
const FILE: &str = "temas.json";
/// Máximo de temas por conversación (los de más peso).
const MAX_PER_CHAT: usize = 5;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Topic {
    pub tema: String,
    /// Palabras o expresiones que lo delatan (sin distinguir mayúsculas ni acentos).
    pub palabras: Vec<String>,
}

fn t(tema: &str, palabras: &[&str]) -> Topic {
    Topic { tema: tema.into(), palabras: palabras.iter().map(|p| p.to_string()).collect() }
}

/// Temas de partida (se guardan en `.nodex/temas.json` para poder editarlos).
pub fn defaults() -> Vec<Topic> {
    vec![
        t("Docker", &["docker", "dockerfile", "docker compose", "contenedor", "contenedores"]),
        t("DockUI", &["dockui", "dockly"]),
        t("NodeX", &["nodex", "vault"]),
        t("IA local", &["ollama", "gguf", "hugging face", "huggingface", "llama.cpp", "qwen", "modelo local"]),
        t("Spotify", &["spotify", "spotipy", "playlist", "playlists"]),
        t("Python", &["python", "pip install", "reportlab", "pandas", "venv"]),
        t("JavaScript", &["javascript", "typescript", "node.js", "nodejs", "npm", "react"]),
        t("HTML y CSS", &["html", "css", "flexbox", "html5"]),
        t("WordPress", &["wordpress", "elementor", "woocommerce"]),
        t("Linux", &["linux", "ubuntu", "debian", "gnome", "systemctl", "apt install"]),
        t("Windows Server", &["windows server", "active directory", "gpo", "visor de eventos", "tareas programadas"]),
        t("PowerShell", &["powershell"]),
        t("Redes", &["dhcp", "subred", "vlan", "router", "tcp ip", "mascara de red", "wireguard"]),
        t("DNS", &["dns", "bind9"]),
        t("FTP", &["ftp", "filezilla", "vsftpd", "sftp"]),
        t("RAID y discos", &["raid", "mdadm", "luks", "cryptsetup", "particion", "particiones"]),
        t("Copias de seguridad", &["copia de seguridad", "copias de seguridad", "backup", "duplicity", "rsync"]),
        t("Ciberseguridad", &["ciberseguridad", "ctf", "nmap", "firewall", "pentesting", "exploit", "vulnerabilidad", "writeup", "kali", "parrot os", "wireshark"]),
        t("Git y GitHub", &["git", "github", "commit", "pull request"]),
        t("Telegram", &["telegram"]),
        t("Bases de datos", &["sql", "sqlite", "mysql", "postgresql", "base de datos"]),
        t("Documentos de Office", &["docx", "xlsx", "pptx", "excel", "powerpoint", "documento word"]),
        t("Música y audio", &["midi", "mp3", "ogg", "beat", "productor", "bpm"]),
        t("Hardware", &["placa base", "procesador", "tarjeta grafica", "nvidia", "gpu"]),
        t("Webmin", &["webmin"]),
        t("Estudios", &["examen", "apuntes", "rubrica", "temario"]),
        t("Videojuegos", &["steam", "epic games", "videojuego", "videojuegos"]),
    ]
}

/// Renombra un tema de `.nodex/temas.json` (y le añade una palabra clave).
/// Si ya existe uno con el nombre nuevo, no toca nada. Devuelve si cambió.
pub fn rename_topic(root: &Path, from: &str, to: &str, keyword: &str) -> bool {
    let path = root.join(META_DIR).join(FILE);
    let Ok(s) = std::fs::read_to_string(&path) else { return false };
    let Ok(mut list) = serde_json::from_str::<Vec<Topic>>(&s) else { return false };
    if list.iter().any(|t| t.tema == to) {
        return false;
    }
    let Some(t) = list.iter_mut().find(|t| t.tema == from) else { return false };
    t.tema = to.to_string();
    if !t.palabras.iter().any(|p| p == keyword) {
        t.palabras.insert(0, keyword.to_string());
    }
    serde_json::to_string_pretty(&list)
        .ok()
        .is_some_and(|s| crate::fs::write_atomic(&path, s.as_bytes()).is_ok())
}

/// Lee `.nodex/temas.json` (y lo crea con los temas de partida si no existe).
pub fn load(root: &Path) -> Vec<Topic> {
    let path = root.join(META_DIR).join(FILE);
    match std::fs::read_to_string(&path) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_else(|_| defaults()),
        Err(_) => {
            let list = defaults();
            if let Ok(s) = serde_json::to_string_pretty(&list) {
                let _ = std::fs::create_dir_all(root.join(META_DIR));
                let _ = crate::fs::write_atomic(&path, s.as_bytes());
            }
            list
        }
    }
}

/// Minúsculas, sin acentos y solo letras y números (lo demás, espacio).
fn normalize(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect()
}

/// Detecta temas en un texto, contando palabras completas.
pub struct Detector {
    names: Vec<String>,
    /// Primera palabra de cada expresión → (tema, expresión completa).
    by_first: HashMap<String, Vec<(usize, Vec<String>)>>,
}

impl Detector {
    pub fn new(topics: &[Topic]) -> Self {
        let mut by_first: HashMap<String, Vec<(usize, Vec<String>)>> = HashMap::new();
        for (i, t) in topics.iter().enumerate() {
            for p in &t.palabras {
                let words: Vec<String> = normalize(p).split_whitespace().map(str::to_string).collect();
                if let Some(first) = words.first() {
                    by_first.entry(first.clone()).or_default().push((i, words));
                }
            }
        }
        Self { names: topics.iter().map(|t| t.tema.trim().to_string()).collect(), by_first }
    }

    pub fn load(root: &Path) -> Self {
        Self::new(&load(root))
    }

    /// Apariciones de cada tema en `text`.
    fn count(&self, text: &str, out: &mut [u32]) {
        let norm = normalize(text);
        let words: Vec<&str> = norm.split_whitespace().collect();
        for (i, w) in words.iter().enumerate() {
            if let Some(cands) = self.by_first.get(*w) {
                for (topic, seq) in cands {
                    if words.len() >= i + seq.len() && seq.iter().zip(&words[i..]).all(|(a, b)| a == b) {
                        out[*topic] += 1;
                    }
                }
            }
        }
    }

    /// Temas de una conversación. Pesa más lo que aparece en el título y en
    /// lo que escribiste tú que lo que respondió el asistente; un tema que solo
    /// se menciona de pasada no cuenta.
    pub fn detect(&self, title: &str, user: &[&str], assistant: &[&str]) -> Vec<String> {
        let n = self.names.len();
        let (mut in_title, mut in_user, mut in_asst) = (vec![0; n], vec![0; n], vec![0; n]);
        self.count(title, &mut in_title);
        for t in user {
            self.count(t, &mut in_user);
        }
        for t in assistant {
            self.count(t, &mut in_asst);
        }
        let mut scored: Vec<(u32, usize)> = (0..n)
            .filter(|&i| in_title[i] > 0 || (in_user[i] > 0 && in_user[i] + in_asst[i] >= 3) || in_asst[i] >= 8)
            .map(|i| (in_title[i] * 10 + in_user[i] * 3 + in_asst[i], i))
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut out: Vec<String> = Vec::new();
        for (_, i) in scored {
            let name = &self.names[i];
            if !name.is_empty() && !out.contains(name) {
                out.push(name.clone());
            }
            if out.len() == MAX_PER_CHAT {
                break;
            }
        }
        out
    }
}

/// Ruta (sin `.md`) de la nota de un tema.
pub fn hub_path(topic: &str) -> String {
    format!("{TOPICS_DIR}/{}", super::safe_name(topic, 80))
}

/// `[[Chats/Temas/Docker|Docker]] · [[…]]`
pub fn links(topics: &[String]) -> String {
    topics.iter().map(|t| format!("[[{}|{}]]", hub_path(t), t.replace(['[', ']', '|'], ""))).collect::<Vec<_>>().join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_topics_by_weight() {
        let d = Detector::new(&defaults());
        // En el título basta una mención.
        assert_eq!(d.detect("Script para exportar canciones de Spotify", &[], &[]), vec!["Spotify"]);
        // Sin acentos ni mayúsculas, y expresiones de varias palabras.
        let user = ["Tengo una COPIA DE SEGURIDAD con rsync", "y quiero montar un RAID 5 con mdadm"];
        let asst = ["Usa mdadm --create para el RAID.", "El backup con rsync va bien."];
        let got = d.detect("Ayuda", &user, &asst);
        assert!(got.contains(&"RAID y discos".to_string()) && got.contains(&"Copias de seguridad".to_string()), "{got:?}");
        // Una mención suelta del asistente no es un tema; palabras completas, no trozos.
        assert!(d.detect("Receta", &["¿cómo hago pan?"], &["Sin docker ni nada: harina y agua. Digital, gitano."]).is_empty());
        // Como mucho cinco.
        let many = "docker spotify python linux github telegram wordpress html";
        assert_eq!(d.detect(many, &[], &[]).len(), MAX_PER_CHAT);
    }

    #[test]
    fn topics_file_is_created_and_editable() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(load(tmp.path()), defaults());
        let custom = vec![t("Pan", &["masa madre"])];
        std::fs::write(tmp.path().join(META_DIR).join(FILE), serde_json::to_string(&custom).unwrap()).unwrap();
        let d = Detector::load(tmp.path());
        assert_eq!(d.detect("Hacer masa madre", &[], &[]), vec!["Pan"]);
        assert_eq!(links(&["Pan".into()]), "[[Chats/Temas/Pan|Pan]]");
    }
}
