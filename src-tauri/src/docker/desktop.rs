//! Instalar y actualizar Docker Desktop desde Dockly.
//!
//! - Versión instalada: la que Windows apunta en «Aplicaciones instaladas».
//! - Última versión: la lista de actualizaciones oficial de Docker (appcast),
//!   la misma que usa Docker Desktop para avisar de novedades.
//! - Instalar: se descarga el instalador oficial, se comprueba que está firmado
//!   por Docker Inc y se ejecuta con permiso de administrador (Windows lo pide).

use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures_util::StreamExt;

use crate::error::{AppError, AppResult};
use crate::models::{DesktopInstallProgress, DockerDesktopInfo};

/// La última versión publicada, según la lista de actualizaciones de Docker.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub size: Option<u64>,
}

static INSTALLING: AtomicBool = AtomicBool::new(false);

fn arch() -> Option<&'static str> {
    match std::env::consts::ARCH {
        "x86_64" => Some("amd64"),
        "aarch64" => Some("arm64"),
        _ => None,
    }
}

fn http() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .user_agent(concat!("Dockly/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub async fn info() -> DockerDesktopInfo {
    let installed = tokio::task::spawn_blocking(installed_version).await.ok().flatten();
    let latest = latest().await.ok();
    let update_available = match (&installed, &latest) {
        (Some(i), Some(l)) => is_newer(&l.version, i),
        _ => false,
    };
    DockerDesktopInfo {
        installed,
        download_size: latest.as_ref().and_then(|l| l.size),
        latest: latest.map(|l| l.version),
        update_available,
        can_install: cfg!(windows) && arch().is_some(),
    }
}

/// Versión de Docker Desktop instalada (registro de Windows), si lo está.
pub fn installed_version() -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Docker Desktop",
                "/v",
                "DisplayVersion",
            ])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        String::from_utf8_lossy(&out.stdout).lines().find_map(|l| {
            let (_, v) = l.split_once("REG_SZ")?;
            let v = v.trim();
            (!v.is_empty()).then(|| v.to_string())
        })
    }
    #[cfg(not(windows))]
    None
}

/// Consulta la última versión en la lista de actualizaciones oficial.
pub async fn latest() -> AppResult<Release> {
    let arch = arch().ok_or_else(|| AppError::InvalidInput("Arquitectura no soportada".into()))?;
    let url = format!("https://desktop.docker.com/win/main/{arch}/appcast.xml");
    let xml = http()?
        .get(&url)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| AppError::Docker(format!("No se pudo consultar la última versión de Docker: {e}")))?
        .text()
        .await
        .map_err(|e| AppError::Docker(e.to_string()))?;
    parse_appcast(&xml).ok_or_else(|| AppError::Docker("Respuesta inesperada de Docker".into()))
}

/// Saca la versión más nueva del appcast (formato Sparkle). Sin dependencias XML:
/// solo se leen los atributos de las etiquetas `<enclosure …>`.
fn parse_appcast(xml: &str) -> Option<Release> {
    let attr = |tag: &str, name: &str| -> Option<String> {
        let key = format!("{name}=\"");
        let start = tag.find(&key)? + key.len();
        let end = tag[start..].find('"')? + start;
        Some(tag[start..end].to_string())
    };
    xml.split("<enclosure")
        .skip(1)
        .filter_map(|rest| {
            let tag = &rest[..rest.find('>')?];
            let url = attr(tag, "url")?;
            if !url.starts_with("https://desktop.docker.com/") {
                return None;
            }
            Some(Release {
                version: attr(tag, "sparkle:shortVersionString")?,
                url,
                size: attr(tag, "length").and_then(|l| l.parse().ok()),
            })
        })
        .max_by(|a, b| compare(&a.version, &b.version))
}

fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |s: &str| -> Vec<u64> { s.split('.').map(|p| p.trim().parse().unwrap_or(0)).collect() };
    let (a, b) = (parts(a), parts(b));
    for i in 0..a.len().max(b.len()) {
        let o = a.get(i).unwrap_or(&0).cmp(b.get(i).unwrap_or(&0));
        if o.is_ne() {
            return o;
        }
    }
    std::cmp::Ordering::Equal
}

/// ¿`candidate` es más nueva que `current`?
pub fn is_newer(candidate: &str, current: &str) -> bool {
    compare(candidate, current).is_gt()
}

/// Descarga el instalador oficial, comprueba su firma y lo ejecuta (instala o
/// actualiza). Windows pide permiso de administrador. Si Docker Desktop está
/// abierto, el propio instalador lo cierra: los contenedores se detienen.
pub async fn install(mut progress: impl FnMut(DesktopInstallProgress)) -> AppResult<bool> {
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Err(AppError::InvalidInput("Ya se está instalando Docker Desktop".into()));
    }
    let result = install_inner(&mut progress).await;
    INSTALLING.store(false, Ordering::SeqCst);
    result
}

async fn install_inner(progress: &mut impl FnMut(DesktopInstallProgress)) -> AppResult<bool> {
    if !cfg!(windows) || arch().is_none() {
        return Err(AppError::InvalidInput("Dockly solo puede instalar Docker Desktop en Windows de 64 bits".into()));
    }
    let release = latest().await?;
    let dir = std::env::temp_dir().join("Dockly");
    std::fs::create_dir_all(&dir).map_err(|e| AppError::Internal(e.to_string()))?;
    let file = dir.join(format!("DockerDesktopInstaller-{}.exe", release.version));

    // 1. Descargar (se reaprovecha si ya estaba entero de un intento anterior).
    let complete = release.size.is_some_and(|s| std::fs::metadata(&file).map(|m| m.len() == s).unwrap_or(false));
    if !complete {
        download(&release, &file, progress).await?;
    }

    // 2. Firma digital de Docker Inc, antes de ejecutarlo como administrador.
    progress(DesktopInstallProgress::Verifying);
    let check = file.clone();
    let signed = tokio::task::spawn_blocking(move || signed_by_docker(&check)).await.unwrap_or(false);
    if !signed {
        let _ = std::fs::remove_file(&file);
        return Err(AppError::Docker(
            "El instalador descargado no tiene una firma válida de Docker Inc. No se ha ejecutado.".into(),
        ));
    }

    // 3. Instalar con permiso de administrador.
    progress(DesktopInstallProgress::Installing);
    let run = file.clone();
    let code = tokio::task::spawn_blocking(move || run_elevated(&run))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))??;
    match code {
        0 | 3010 => {
            let _ = std::fs::remove_file(&file);
            let restart = code == 3010;
            progress(DesktopInstallProgress::Done { restart });
            Ok(restart)
        }
        1223 => Err(AppError::InvalidInput(
            "Se canceló el permiso de administrador. Docker Desktop necesita instalarse como administrador.".into(),
        )),
        c => Err(AppError::Docker(format!(
            "El instalador de Docker terminó con el código {c}. Puedes probar a ejecutarlo tú: {}",
            file.display()
        ))),
    }
}

async fn download(
    release: &Release,
    file: &Path,
    progress: &mut impl FnMut(DesktopInstallProgress),
) -> AppResult<()> {
    let resp = http()?
        .get(&release.url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| AppError::Docker(format!("No se pudo descargar Docker Desktop: {e}")))?;
    let total = resp.content_length().or(release.size);
    let partial = file.with_extension("part");
    let mut out = std::fs::File::create(&partial).map_err(|e| AppError::Internal(e.to_string()))?;
    let mut downloaded: u64 = 0;
    let mut last = 0u64;
    let mut stream = resp.bytes_stream();
    progress(DesktopInstallProgress::Downloading { downloaded: 0, total });
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| AppError::Docker(format!("Se cortó la descarga: {e}")))?;
        out.write_all(&chunk).map_err(|e| AppError::Internal(format!("No se pudo guardar el instalador: {e}")))?;
        downloaded += chunk.len() as u64;
        // Un aviso cada ~4 MB: suficiente para una barra fluida.
        if downloaded - last >= 4 * 1024 * 1024 {
            last = downloaded;
            progress(DesktopInstallProgress::Downloading { downloaded, total });
        }
    }
    drop(out);
    if total.is_some_and(|t| t != downloaded) {
        let _ = std::fs::remove_file(&partial);
        return Err(AppError::Docker("La descarga quedó incompleta. Vuelve a intentarlo.".into()));
    }
    progress(DesktopInstallProgress::Downloading { downloaded, total });
    std::fs::rename(&partial, file).map_err(|e| AppError::Internal(e.to_string()))
}

fn ps_quote(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "''"))
}

fn powershell(script: &str) -> std::io::Result<std::process::Output> {
    let mut cmd = std::process::Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.output()
}

/// ¿Firma Authenticode válida y emitida a Docker Inc?
fn signed_by_docker(file: &Path) -> bool {
    let script = format!(
        "$s = Get-AuthenticodeSignature -FilePath {}; \"$($s.Status)|$($s.SignerCertificate.Subject)\"",
        ps_quote(file)
    );
    powershell(&script)
        .map(|o| {
            let out = String::from_utf8_lossy(&o.stdout);
            let (status, subject) = out.trim().split_once('|').unwrap_or(("", ""));
            status == "Valid" && subject.contains("O=Docker Inc")
        })
        .unwrap_or(false)
}

/// Ejecuta el instalador como administrador y espera. Devuelve su código de
/// salida (1223 si el usuario rechaza el permiso).
fn run_elevated(file: &Path) -> AppResult<i32> {
    let script = format!(
        "try {{ $p = Start-Process -FilePath {} -ArgumentList 'install','--quiet','--accept-license','--backend=wsl-2' \
         -Verb RunAs -Wait -PassThru -ErrorAction Stop; exit $p.ExitCode }} catch {{ exit 1223 }}",
        ps_quote(file)
    );
    let out = powershell(&script).map_err(|e| AppError::Internal(format!("No se pudo lanzar el instalador: {e}")))?;
    Ok(out.status.code().unwrap_or(-1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPCAST: &str = r#"<rss><channel>
      <item><title>Version 4.98.0</title>
        <enclosure url="https://desktop.docker.com/win/main/amd64/245422/Docker Desktop Installer.exe" sparkle:version="245422" sparkle:shortVersionString="4.98.0" length="600" type="application/octet-stream"></enclosure></item>
      <item><title>Version 4.99.0 (245822)</title>
        <enclosure url="https://desktop.docker.com/win/main/amd64/245822/Docker Desktop Installer.exe" sparkle:version="245822" sparkle:shortVersionString="4.99.0" length="623969712" type="application/octet-stream" d4w:url=""></enclosure></item>
      <item><enclosure url="https://evil.example.com/x.exe" sparkle:shortVersionString="9.0.0" length="1"></enclosure></item>
    </channel></rss>"#;

    #[test]
    fn picks_newest_official_release() {
        let r = parse_appcast(APPCAST).unwrap();
        assert_eq!(r.version, "4.99.0");
        assert_eq!(r.size, Some(623_969_712));
        assert!(r.url.starts_with("https://desktop.docker.com/") && r.url.contains("245822"));
        assert_eq!(parse_appcast("<rss></rss>"), None);
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("4.99.0", "4.98.0"));
        assert!(is_newer("4.100.0", "4.99.1"));
        assert!(is_newer("5.0", "4.99.9"));
        assert!(!is_newer("4.98.0", "4.98.0"));
        assert!(!is_newer("4.98.0", "4.98.0.1"));
    }

    /// En un Windows con Docker Desktop: versión instalada y firma de su programa.
    #[test]
    #[ignore = "requiere Docker Desktop instalado"]
    fn reads_installed_docker_desktop() {
        let v = installed_version().expect("versión instalada");
        assert!(v.split('.').count() >= 2, "{v}");
        let exe = crate::docker::diagnostics::docker_desktop_path().expect("Docker Desktop.exe");
        assert!(signed_by_docker(&exe), "Docker Desktop.exe debería estar firmado por Docker Inc");
        // Un programa firmado por otro (Microsoft) no pasa.
        let other = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap()).join("notepad.exe");
        assert!(!signed_by_docker(&other));
    }

    /// Contra internet: la lista oficial de Docker responde y trae una versión.
    #[tokio::test]
    #[ignore = "requiere internet"]
    async fn reads_official_appcast() {
        let r = latest().await.expect("appcast");
        assert!(r.version.starts_with('4') || r.version.starts_with('5'));
        assert!(r.size.unwrap_or(0) > 100_000_000);
    }
}
