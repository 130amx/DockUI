//! Imágenes. En la Fase 3 solo lo necesario para crear contenedores:
//! comprobar si existe una imagen y descargarla con progreso.

use std::collections::HashMap;

use bollard::query_parameters::{
    CreateImageOptionsBuilder, InspectImageOptions, ListContainersOptionsBuilder, ListImagesOptions,
    PruneImagesOptionsBuilder, RemoveImageOptionsBuilder, SearchImagesOptionsBuilder,
};
use bollard::Docker;
use futures_util::StreamExt;

use crate::docker::system::container_name;
use crate::error::{AppError, AppResult};
use crate::models::{HubImage, ImageDetails, ImageItem, ImageLayer, KeyValue, PruneResult};

/// Añade `:latest` si la referencia no tiene etiqueta ni digest (como hace la CLI;
/// sin ella, la API descargaría todas las etiquetas).
pub fn normalize_ref(image: &str) -> String {
    let image = image.trim();
    let last = image.rsplit('/').next().unwrap_or(image);
    if image.contains('@') || last.contains(':') {
        image.to_string()
    } else {
        format!("{image}:latest")
    }
}

pub async fn exists(docker: &Docker, image: &str) -> AppResult<bool> {
    match docker.inspect_image(image, None::<InspectImageOptions>).await {
        Ok(_) => Ok(true),
        Err(e) => match AppError::from(e) {
            AppError::NotFound(_) => Ok(false),
            other => Err(other),
        },
    }
}

/// Progreso agregado de todas las capas (bytes).
#[derive(Debug, Clone, Copy)]
pub struct Progress {
    pub completed: u64,
    pub total: u64,
}

impl Progress {
    pub fn percent(&self) -> Option<f64> {
        (self.total > 0).then(|| (self.completed as f64 / self.total as f64 * 100.0).min(100.0))
    }
}

/// Descarga una imagen informando del progreso agregado de todas las capas.
pub async fn pull(
    docker: &Docker,
    image: &str,
    mut on_progress: impl FnMut(Progress, String),
) -> AppResult<()> {
    let opts = CreateImageOptionsBuilder::default().from_image(image).build();
    let mut stream = docker.create_image(Some(opts), None, None);
    // capa → (descargado, total)
    let mut layers: HashMap<String, (i64, i64)> = HashMap::new();

    while let Some(item) = stream.next().await {
        let info = item?;
        if let Some(err) = info.error_detail.and_then(|e| e.message) {
            return Err(AppError::Docker(err));
        }
        let status = info.status.unwrap_or_default();
        if let (Some(id), Some(detail)) = (info.id.as_ref(), info.progress_detail.as_ref()) {
            if status.starts_with("Downloading") {
                if let (Some(cur), Some(total)) = (detail.current, detail.total) {
                    layers.insert(id.clone(), (cur, total.max(1)));
                }
            } else if status.starts_with("Download complete") || status.starts_with("Pull complete") {
                if let Some(entry) = layers.get_mut(id) {
                    entry.0 = entry.1;
                }
            }
        }
        let (cur, total) = layers.values().fold((0i64, 0i64), |a, (c, t)| (a.0 + c, a.1 + t));
        on_progress(Progress { completed: cur.max(0) as u64, total: total.max(0) as u64 }, status);
    }
    Ok(())
}

/// Etiquetas de las imágenes locales (para sugerir en el formulario).
pub async fn local_tags(docker: &Docker) -> AppResult<Vec<String>> {
    let images = docker.list_images(None::<ListImagesOptions>).await?;
    let mut tags: Vec<String> = images
        .into_iter()
        .flat_map(|i| i.repo_tags)
        .filter(|t| t != "<none>:<none>")
        .collect();
    tags.sort();
    tags.dedup();
    Ok(tags)
}

// ── Gestión (Fase 4) ────────────────────────────────────────────────────────

/// id de imagen → nombres de los contenedores que la usan (en cualquier estado).
async fn usage(docker: &Docker) -> AppResult<HashMap<String, Vec<String>>> {
    let opts = ListContainersOptionsBuilder::default().all(true).build();
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for c in docker.list_containers(Some(opts)).await? {
        if let Some(id) = c.image_id.clone() {
            map.entry(id).or_default().push(container_name(&c));
        }
    }
    Ok(map)
}

pub async fn list(docker: &Docker) -> AppResult<Vec<ImageItem>> {
    let (images, used) = tokio::try_join!(
        async { Ok::<_, AppError>(docker.list_images(None::<ListImagesOptions>).await?) },
        usage(docker)
    )?;
    let mut items: Vec<ImageItem> = images
        .into_iter()
        .map(|i| {
            let mut tags: Vec<String> = i.repo_tags.into_iter().filter(|t| t != "<none>:<none>").collect();
            tags.sort();
            ImageItem {
                used_by: used.get(&i.id).cloned().unwrap_or_default(),
                id: i.id,
                tags,
                size: i.size,
                created: i.created,
            }
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.created));
    Ok(items)
}

pub async fn inspect(docker: &Docker, id: &str) -> AppResult<ImageDetails> {
    let (img, history, used) = tokio::try_join!(
        async { Ok::<_, AppError>(docker.inspect_image(id, None::<InspectImageOptions>).await?) },
        async { Ok::<_, AppError>(docker.image_history(id).await?) },
        usage(docker)
    )?;
    let raw = serde_json::to_string_pretty(&img).unwrap_or_default();
    let config = img.config.clone().unwrap_or_default();
    let image_id = img.id.clone().unwrap_or_default();

    let kv = |s: &String| {
        let (k, v) = s.split_once('=').unwrap_or((s.as_str(), ""));
        KeyValue { key: k.to_string(), value: v.to_string() }
    };
    let mut labels: Vec<KeyValue> = config
        .labels
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(|(key, value)| KeyValue { key, value })
        .collect();
    labels.sort_by(|a, b| a.key.cmp(&b.key));

    let platform = [img.os.clone(), img.architecture.clone(), img.variant.clone()]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/");

    Ok(ImageDetails {
        used_by: used.get(&image_id).cloned().unwrap_or_default(),
        id: image_id,
        tags: img.repo_tags.clone().unwrap_or_default(),
        digests: img.repo_digests.clone().unwrap_or_default(),
        size: img.size.unwrap_or(0),
        created: img.created.map(|d| d.to_string()),
        platform,
        author: img.author.clone().filter(|a| !a.is_empty()),
        command: config
            .entrypoint
            .clone()
            .unwrap_or_default()
            .into_iter()
            .chain(config.cmd.clone().unwrap_or_default())
            .collect::<Vec<_>>()
            .join(" "),
        working_dir: config.working_dir.clone().filter(|w| !w.is_empty()),
        user: config.user.clone().filter(|u| !u.is_empty()),
        exposed_ports: config.exposed_ports.clone().unwrap_or_default(),
        volumes: config.volumes.clone().unwrap_or_default(),
        env: config.env.clone().unwrap_or_default().iter().map(kv).collect(),
        labels,
        layers: history
            .into_iter()
            .map(|h| ImageLayer {
                created_by: clean_layer_command(&h.created_by),
                size: h.size,
                created: h.created,
            })
            .collect(),
        raw,
    })
}

/// `/bin/sh -c #(nop) CMD ["nginx"]` → `CMD ["nginx"]`
fn clean_layer_command(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_prefix("/bin/sh -c #(nop) ").unwrap_or(s);
    let s = s.strip_prefix("/bin/sh -c ").map(|r| format!("RUN {r}")).unwrap_or_else(|| s.to_string());
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Elimina una imagen (todas sus etiquetas). Se niega si algún contenedor la usa,
/// para no dejar contenedores rotos: hay que eliminarlos antes.
pub async fn remove(docker: &Docker, id: &str) -> AppResult<()> {
    let item = list(docker)
        .await?
        .into_iter()
        .find(|i| i.id == id)
        .ok_or_else(|| AppError::NotFound("La imagen ya no existe".into()))?;
    if !item.used_by.is_empty() {
        return Err(AppError::Conflict(format!(
            "La usan estos contenedores: {}. Elimínalos antes.",
            item.used_by.join(", ")
        )));
    }
    // force: necesario cuando la imagen tiene varias etiquetas. Es seguro porque
    // ya se ha comprobado que ningún contenedor la usa.
    let opts = RemoveImageOptionsBuilder::default().force(item.tags.len() > 1).build();
    docker.remove_image(id, Some(opts), None).await?;
    Ok(())
}

/// Elimina las imágenes huérfanas (sin etiqueta y sin contenedores).
pub async fn prune_dangling(docker: &Docker) -> AppResult<PruneResult> {
    let opts = PruneImagesOptionsBuilder::default()
        .filters(&HashMap::from([("dangling", vec!["true"])]))
        .build();
    let r = docker.prune_images(Some(opts)).await?;
    Ok(PruneResult {
        deleted: r.images_deleted.unwrap_or_default().iter().filter(|d| d.deleted.is_some()).count() as u32,
        space_reclaimed: r.space_reclaimed.unwrap_or(0),
    })
}

/// Busca en Docker Hub (a través del propio Engine).
pub async fn search_hub(docker: &Docker, term: &str) -> AppResult<Vec<HubImage>> {
    let term = term.trim();
    if term.is_empty() {
        return Ok(Vec::new());
    }
    let opts = SearchImagesOptionsBuilder::default().term(term).limit(20).build();
    let mut items: Vec<HubImage> = docker
        .search_images(opts)
        .await?
        .into_iter()
        .filter_map(|i| {
            Some(HubImage {
                name: i.name?,
                description: i.description.unwrap_or_default(),
                stars: i.star_count.unwrap_or(0),
                official: i.is_official.unwrap_or(false),
            })
        })
        .collect();
    // Oficiales primero; después, por estrellas.
    items.sort_by(|a, b| b.official.cmp(&a.official).then(b.stars.cmp(&a.stars)));
    Ok(items)
}

/// Valida una referencia de imagen introducida por el usuario.
pub fn validate_ref(r: &str) -> AppResult<String> {
    let r = r.trim();
    let ok = !r.is_empty()
        && r.len() <= 255
        && r.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | ':' | '@'))
        && !r.starts_with(['-', '/', ':', '@']);
    if !ok {
        return Err(AppError::InvalidInput(format!(
            "«{r}» no es un nombre de imagen válido (p. ej. nginx, postgres:16, ghcr.io/usuario/app:1.0)"
        )));
    }
    Ok(normalize_ref(&r.to_lowercase_repo()))
}

trait LowercaseRepo {
    fn to_lowercase_repo(&self) -> String;
}

impl LowercaseRepo for str {
    /// El repositorio debe ir en minúsculas; la etiqueta puede tener mayúsculas.
    fn to_lowercase_repo(&self) -> String {
        let (name, rest) = match self.find(['@']) {
            Some(i) => self.split_at(i),
            None => {
                let last_slash = self.rfind('/').map(|i| i + 1).unwrap_or(0);
                match self[last_slash..].find(':') {
                    Some(i) => self.split_at(last_slash + i),
                    None => (self, ""),
                }
            }
        };
        format!("{}{rest}", name.to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_ref;

    #[test]
    fn normalizes_references() {
        assert_eq!(normalize_ref("nginx"), "nginx:latest");
        assert_eq!(normalize_ref("nginx:1.27"), "nginx:1.27");
        assert_eq!(normalize_ref("ollama/ollama"), "ollama/ollama:latest");
        assert_eq!(normalize_ref("localhost:5000/app"), "localhost:5000/app:latest");
        assert_eq!(normalize_ref("localhost:5000/app:v2"), "localhost:5000/app:v2");
        assert_eq!(normalize_ref("alpine@sha256:abc"), "alpine@sha256:abc");
    }

    #[test]
    fn validates_user_references() {
        use super::validate_ref;
        assert_eq!(validate_ref(" Nginx ").unwrap(), "nginx:latest");
        assert_eq!(validate_ref("Postgres:16-Alpine").unwrap(), "postgres:16-Alpine");
        assert_eq!(validate_ref("ghcr.io/User/App:V1").unwrap(), "ghcr.io/user/app:V1");
        assert_eq!(validate_ref("localhost:5000/app").unwrap(), "localhost:5000/app:latest");
        assert!(validate_ref("nginx; rm -rf /").is_err());
        assert!(validate_ref("").is_err());
        assert!(validate_ref("-x").is_err());
    }

    #[test]
    fn cleans_layer_commands() {
        use super::clean_layer_command;
        assert_eq!(clean_layer_command("/bin/sh -c #(nop)  CMD [\"nginx\"]"), "CMD [\"nginx\"]");
        assert_eq!(clean_layer_command("/bin/sh -c apt-get   update"), "RUN apt-get update");
        assert_eq!(clean_layer_command("COPY file:abc in / "), "COPY file:abc in /");
    }

    /// Ciclo completo contra el Engine real: buscar en Docker Hub, descargar con
    /// progreso, listar, inspeccionar, comprobar el bloqueo por uso, eliminar.
    #[tokio::test]
    #[ignore = "requiere Docker Engine e internet; descarga hello-world (~10 kB)"]
    async fn image_lifecycle_against_real_engine() {
        use super::*;
        use crate::docker::{connection, containers};
        use crate::models::CreateContainerSpec;

        let docker = connection::connect().await.expect("Engine");
        let hub = search_hub(&docker, "hello-world").await.expect("buscar");
        assert!(hub.iter().any(|h| h.name == "hello-world" && h.official));

        let reference = validate_ref("hello-world").unwrap();
        let had = exists(&docker, &reference).await.unwrap();
        let mut last = None;
        pull(&docker, &reference, |p, _| last = Some(p)).await.expect("descargar");
        println!("progreso final: {last:?}");

        let item = list(&docker).await.unwrap().into_iter().find(|i| i.tags.contains(&reference)).expect("en la lista");
        let d = inspect(&docker, &item.id).await.expect("inspeccionar");
        println!("capas: {} · plataforma: {} · comando: {}", d.layers.len(), d.platform, d.command);
        assert!(!d.layers.is_empty());
        assert_eq!(d.command, "/hello");

        // Con un contenedor que la usa, eliminar debe negarse.
        let spec = CreateContainerSpec {
            image: reference.clone(),
            name: Some(format!("dockly-img-test-{}", std::process::id())),
            ports: vec![],
            env: vec![],
            volumes: vec![],
            restart_policy: "no".into(),
            command: None,
            start: false,
            gpu: None,
        };
        let cid = containers::create(&docker, spec, |_| {}).await.expect("crear");
        let err = remove(&docker, &item.id).await.expect_err("debe negarse");
        println!("bloqueo: {err}");
        containers::remove(&docker, &cid, true, true).await.unwrap();

        if !had {
            remove(&docker, &item.id).await.expect("eliminar");
            assert!(!exists(&docker, &reference).await.unwrap());
        }
    }
}


