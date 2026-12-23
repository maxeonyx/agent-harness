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

/// The largest image sent, in bytes: 4 MB as base64, so that a request, which
/// holds 32 MB, has room for several. The API takes one of up to 10 MB.
pub const MAX_BYTES: usize = 3 << 20;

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

/// Makes a base64 `source` an image the API takes, in any request, as
/// [`fitted`] does; whether that changed it. Its media type is made what its
/// bytes are. `Err` says why there is no image to send. Any other source is
/// the API's to fetch, and left as it is.
pub fn fit(source: &mut Value) -> Result<bool, String> {
    if source["type"] != "base64" {
        return Ok(false);
    }
    let bytes = decoded(source).ok_or("its data is not base64")?;
    let fitted = fitted(&bytes)?;
    let changed = fitted.smaller.is_some() || source["media_type"] != fitted.media_type;
    if let Some(smaller) = fitted.smaller {
        source["data"] = STANDARD.encode(smaller).into();
    }
    source["media_type"] = fitted.media_type.into();
    Ok(changed)
}

/// An image as a model can be shown it.
pub struct Fitted {
    pub media_type: &'static str,
    /// Its bytes, where the ones given were too large.
    pub smaller: Option<Vec<u8>>,
    /// Its width and height in pixels, as it was given and as it is seen.
    pub was: (u32, u32),
    pub seen: (u32, u32),
}

/// The image `bytes` are, made one the API takes: scaled down if it is too
/// large, and then a JPEG if it was one or if it would still be too large as
/// a PNG. `Err` says why there is none.
pub fn fitted(bytes: &[u8]) -> Result<Fitted, String> {
    let Some((format, media_type)) = kind(bytes) else {
        return Err("it is not a PNG, JPEG, GIF or WebP, the only kinds you can be shown".into());
    };
    // Decoded whole: the API refuses one damaged after its header, too.
    let image = image::load_from_memory_with_format(bytes, format)
        .map_err(|_| "its data is damaged or cut short")?;
    let was = (image.width(), image.height());
    if was.0.max(was.1) <= MAX_EDGE && bytes.len() <= MAX_BYTES {
        return Ok(Fitted {
            media_type,
            smaller: None,
            was,
            seen: was,
        });
    }
    let image = match was.0.max(was.1) > MAX_EDGE {
        true => image.resize(MAX_EDGE, MAX_EDGE, FilterType::Triangle),
        false => image,
    };
    let written = |format| {
        let mut out = Cursor::new(Vec::new());
        match format {
            ImageFormat::Jpeg => image.to_rgb8().write_to(&mut out, format),
            _ => image.write_to(&mut out, format),
        }
        .map(|()| out.into_inner())
        .map_err(|e| format!("it is too large, and could not be scaled down: {e}"))
    };
    let (media_type, smaller) = match format {
        ImageFormat::Jpeg => (media_type, written(format)?),
        _ => match written(ImageFormat::Png)? {
            png if png.len() > MAX_BYTES => ("image/jpeg", written(ImageFormat::Jpeg)?),
            png => ("image/png", png),
        },
    };
    Ok(Fitted {
        media_type,
        smaller: Some(smaller),
        was,
        seen: (image.width(), image.height()),
    })
}

/// Whether `bytes` are an image of a kind the API takes.
pub fn is(bytes: &[u8]) -> bool {
    kind(bytes).is_some()
}

/// The kind of image `bytes` are, and the API's name for it, if it takes
/// that kind.
fn kind(bytes: &[u8]) -> Option<(ImageFormat, &'static str)> {
    let format = image::guess_format(bytes).ok()?;
    let media_type = match format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::Gif => "image/gif",
        ImageFormat::WebP => "image/webp",
        _ => return None,
    };
    Some((format, media_type))
}
