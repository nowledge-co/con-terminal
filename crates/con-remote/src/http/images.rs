use axum::{
    Json,
    body::to_bytes,
    extract::{Path, Request, State},
    http::{StatusCode, header},
};
use uuid::Uuid;

use super::{RemoteOrigin, Surface, single_header};
use crate::{
    DeviceId,
    attachment::{ImageFile, ImageScope, MAX_IMAGE_BYTES, PrepareError},
    control::LeaseId,
};

fn check_access(surface: &Surface, device: DeviceId, lease: LeaseId) -> Result<(), StatusCode> {
    if !surface
        .endpoint
        .as_ref()
        .is_some_and(|endpoint| endpoint.supports_images())
    {
        return Err(StatusCode::FORBIDDEN);
    }
    if !surface.owner.controls(device, lease) {
        return Err(StatusCode::CONFLICT);
    }
    Ok(())
}

pub(super) async fn upload(
    State(origin): State<RemoteOrigin>,
    Path(surface): Path<Uuid>,
    request: Request,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let headers = request.headers().clone();
    let lease = single_header(&headers, "con-input-lease")
        .and_then(|value| Uuid::parse_str(value).ok())
        .map(LeaseId::from_uuid)
        .ok_or(StatusCode::BAD_REQUEST)?;
    if single_header(&headers, header::CONTENT_TYPE.as_str()) != Some("application/octet-stream") {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    origin
        .authorized(&headers, surface, |_, _, surface, device, _| {
            check_access(surface, device, lease)
        })
        .await?;
    let slot = origin
        .0
        .upload_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let body = to_bytes(request.into_body(), MAX_IMAGE_BYTES)
        .await
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let image = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        ImageFile::prepare(&body)
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
    .map_err(|error| match error {
        PrepareError::InvalidImage => StatusCode::UNSUPPORTED_MEDIA_TYPE,
        PrepareError::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
    })?;
    origin
        .authorized(
            &headers,
            surface,
            |authority, staging, target, owner, now| {
                check_access(target, owner, lease)?;
                let scope = ImageScope {
                    owner,
                    lease,
                    surface,
                };
                let ticket = staging
                    .stage(authority, scope, image, now)
                    .ok_or(StatusCode::TOO_MANY_REQUESTS)?;
                Ok(Json(serde_json::json!({ "upload_id": ticket })))
            },
        )
        .await
}
