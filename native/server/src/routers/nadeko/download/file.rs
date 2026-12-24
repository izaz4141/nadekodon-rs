use crate::utils::server::SharedState;
use axum::{
    body::Body,
    extract::{Path, Request, State},
    http::{StatusCode, header},
    response::IntoResponse,
};
use http_body_util::BodyExt;
use nadeko_server::attachment;
use nadekodon_core::utils::{logger, types::DownloadState};
use serde::Deserialize;
use std::path::{Path as FsPath, PathBuf};
use tower_http::services::fs::ServeFile;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

fn download_filename(path: &FsPath) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("download")
        .to_string()
}

async fn single_file_in(dir: &FsPath) -> std::io::Result<Option<PathBuf>> {
    let mut entries = tokio::fs::read_dir(dir).await?;
    let mut found: Option<PathBuf> = None;

    while let Some(entry) = entries.next_entry().await? {
        if found.is_some() {
            return Ok(None);
        }

        let path = entry.path();
        if path.is_file() {
            found = Some(path);
        } else {
            return Ok(None);
        }
    }

    Ok(found)
}

#[derive(Deserialize, ToSchema, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct DownloadFilePath {
    pub id: String,
}

#[utoipa::path(
    get,
    path = "/api/nadeko/download/file/{id}",
    tags = ["nadeko.download"],
    security(("ApiKeyAuth" = []), ("LaxCookieAuth" = [])),
    params(DownloadFilePath),
    responses(
        (status = 200, description = "File downloaded", body = Vec<u8>),
        (status = 206, description = "Partial content"),
        (status = 400, description = "Invalid ID"),
        (status = 403, description = "Download not completed"),
        (status = 404, description = "File not found")
    )
)]
pub async fn handle_download_file(
    State(state): State<SharedState>,
    Path(payload): Path<DownloadFilePath>,
    request: Request<Body>,
) -> impl IntoResponse {
    let uuid = match Uuid::parse_str(&payload.id) {
        Ok(u) => u,
        Err(_) => return (StatusCode::BAD_REQUEST, "Invalid ID").into_response(),
    };

    let dm = state.context.dm().await;
    let info = match dm.info(uuid).await {
        Ok(info) => info,
        Err(e) => {
            logger::error(&format!(
                "Failed to get download info for {}: {}",
                payload.id, e
            ));
            return (StatusCode::NOT_FOUND, "Download not found").into_response();
        }
    };

    if !matches!(
        info.state,
        DownloadState::Completed | DownloadState::Seeding
    ) {
        return (
            StatusCode::FORBIDDEN,
            "Download must be completed or seeding to download",
        )
            .into_response();
    }

    let path = PathBuf::from(&info.dest);
    if !path.exists() {
        return (StatusCode::NOT_FOUND, "File not found on disk").into_response();
    }

    let (serve_path, filename, archive) = if path.is_dir() {
        match single_file_in(&path).await {
            Ok(Some(file)) => {
                let filename = download_filename(&file);
                (file, filename, None)
            }
            Ok(None) => match state.context.get_or_build_archive(uuid, &path).await {
                Ok(artifact) => (
                    artifact.path().to_path_buf(),
                    artifact.filename().to_string(),
                    Some(artifact),
                ),
                Err(e) => {
                    logger::error(&format!("Failed to zip directory {:?}: {}", path, e));
                    return (StatusCode::INTERNAL_SERVER_ERROR, "Failed to zip directory")
                        .into_response();
                }
            },
            Err(e) => {
                logger::error(&format!("Failed to read directory {:?}: {}", path, e));
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to read directory",
                )
                    .into_response();
            }
        }
    } else if path.is_file() {
        let filename = download_filename(&path);
        (path, filename, None)
    } else {
        return (StatusCode::NOT_FOUND, "File not found on disk").into_response();
    };

    let mut svc = ServeFile::new(&serve_path);
    let res = match svc.try_call(request).await {
        Ok(res) => res,
        Err(e) => {
            logger::error(&format!("Failed to serve file {:?}: {}", serve_path, e));
            return (StatusCode::INTERNAL_SERVER_ERROR, "Failed to serve file").into_response();
        }
    };

    let (parts, body) = res.map(Body::new).into_parts();
    // The archive must outlive the response body, not just this handler: the
    // body streams from the file after the handler has returned.
    let body = match archive {
        Some(artifact) => Body::new(body.map_frame(move |frame| {
            let _ = &artifact;
            frame
        })),
        None => body,
    };
    let mut res = axum::http::Response::from_parts(parts, body);
    res.headers_mut()
        .insert(header::CONTENT_DISPOSITION, attachment::header(&filename));

    res.into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn detects_single_file_directory() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert_eq!(single_file_in(dir.path()).await.expect("read"), None);

        std::fs::write(dir.path().join("episode.mkv"), b"video").expect("write");
        assert_eq!(
            single_file_in(dir.path()).await.expect("read"),
            Some(dir.path().join("episode.mkv"))
        );

        std::fs::write(dir.path().join("episode.srt"), b"subs").expect("write");
        assert_eq!(single_file_in(dir.path()).await.expect("read"), None);
    }
}
