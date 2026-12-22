//! The images in a message's content: each one found at any depth, read,
//! and made one the API accepts in any request ([`fit`]).

use std::io::Cursor;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::imageops::FilterType;
use image::{ImageFormat, ImageReader};
use serde_json::Value;

/// The longest edge an image is sent with. The API scales a longer one down
/// to this before the model sees it (2576 px from Claude 4.7, 1568 px
/// before), and refuses an edge over 3000 px once a request holds more than
/// 20 images, so shrinking to it loses nothing the model would have seen and
/// holds for a request with any number of images.
const MAX_EDGE: u32 = 2576;

/// The largest image the API takes, in bytes before base64: "image exceeds
/// 10 MB maximum", counted in base64.
const MAX_BYTES: usize = 10 * 1024 * 1024 / 4 * 3;

/// Calls `f` with the `source` of every image block in `value` (a message's
/// JSON blocks), at any depth (a tool result's images too), always in the
/// same order for the same value: the `n`th call is its `n`th image.
pub fn each_image(value: &mut Value, f: &mut impl FnMut(&mut Value)) {
    match value {
        Value::Object(block) if block.get("type").and_then(Value::as_str) == Some("image") => {
            if let Some(source) = block.get_mut("source") {
                f(source);
            }
        }
        Value::Object(members) => members.values_mut().for_each(|v| each_image(v, f)),
        Value::Array(items) => items.iter_mut().for_each(|v| each_image(v, f)),
        _ => {}
    }
}

/// The image a base64 `source` holds, as bytes; none for any other source.
pub fn decoded(source: &Value) -> Option<Vec<u8>> {
    STANDARD.decode(source.get("data")?.as_str()?).ok()
}

/// An image's width and height in pixels, from its header.
pub fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    reader.into_dimensions().ok()
}

/// Makes a base64 `source` an image the API takes, in any request; whether
/// that changed it. One too large is scaled down, and is a JPEG if it was one
/// or if it would still be too large as a PNG; and its media type is made
/// what its bytes are. `Err` says why there is no image to send. Any other
/// source is the API's to fetch, and left as it is.
pub(crate) fn fit(source: &mut Value) -> Result<bool, String> {
    if source["type"] != "base64" {
        return Ok(false);
    }
    let bytes = decoded(source).ok_or("its data is not base64")?;
    let format = image::guess_format(&bytes).ok();
    let Some((format, media_type)) = format.and_then(|f| Some((f, media_type(f)?))) else {
        return Err("it is not a PNG, JPEG, GIF or WebP, the only kinds you can be shown".into());
    };
    // Decoded whole: the API refuses one damaged after its header, too.
    let image = image::load_from_memory_with_format(&bytes, format)
        .map_err(|_| "its data is damaged or cut short")?;
    if image.width().max(image.height()) <= MAX_EDGE && bytes.len() <= MAX_BYTES {
        let mislabelled = source["media_type"] != media_type;
        source["media_type"] = media_type.into();
        return Ok(mislabelled);
    }
    let image = match image.width().max(image.height()) > MAX_EDGE {
        true => image.resize(MAX_EDGE, MAX_EDGE, FilterType::Triangle),
        false => image,
    };
    let written = |format| {
        let mut out = Cursor::new(Vec::new());
        match format {
            ImageFormat::Jpeg => image.to_rgb8().write_to(&mut out, format),
            _ => image.write_to(&mut out, format),
        }
        .map(|()| (format, out.into_inner()))
        .map_err(|e| format!("it is too large, and could not be scaled down: {e}"))
    };
    let (format, bytes) = match format {
        ImageFormat::Jpeg => written(ImageFormat::Jpeg)?,
        _ => match written(ImageFormat::Png)? {
            (_, png) if png.len() > MAX_BYTES => written(ImageFormat::Jpeg)?,
            png => png,
        },
    };
    source["data"] = STANDARD.encode(bytes).into();
    source["media_type"] = self::media_type(format).into();
    Ok(true)
}

/// The API's name for `format`, if it takes images in it.
fn media_type(format: ImageFormat) -> Option<&'static str> {
    match format {
        ImageFormat::Png => Some("image/png"),
        ImageFormat::Jpeg => Some("image/jpeg"),
        ImageFormat::Gif => Some("image/gif"),
        ImageFormat::WebP => Some("image/webp"),
        _ => None,
    }
}
