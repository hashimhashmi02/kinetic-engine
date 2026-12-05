//! Images placed in a scene: PNG or JPEG files, kept encoded.
//!
//! A scene brings its images as bytes, usually with `include_bytes!`, so a timeline holds
//! everything it shows and plays the same anywhere. Only the header is read here, for the
//! size; decoding to pixels happens in the renderer.

use std::fmt;

use base64::Engine as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The file formats an image can be in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImageFormat {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
}

/// The bytes are not a PNG or JPEG image this can read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageError(String);

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for ImageError {}

/// An encoded image and what its header says about it.
#[derive(Clone)]
pub struct ImageData {
    format: ImageFormat,
    width: u32,
    height: u32,
    hash: u64,
    bytes: Vec<u8>,
}

impl ImageData {
    /// Reads the header of a PNG or JPEG file held in `bytes`.
    pub fn from_bytes(bytes: impl Into<Vec<u8>>) -> Result<Self, ImageError> {
        let bytes = bytes.into();
        let format = match imagesize::image_type(&bytes) {
            Ok(imagesize::ImageType::Png) => ImageFormat::Png,
            Ok(imagesize::ImageType::Jpeg) => ImageFormat::Jpeg,
            Ok(other) => {
                return Err(ImageError(format!(
                    "{other:?} images are not supported; use PNG or JPEG"
                )))
            }
            Err(error) => return Err(ImageError(format!("not an image this can read: {error}"))),
        };
        let size = imagesize::blob_size(&bytes)
            .map_err(|e| ImageError(format!("could not read the image's size: {e}")))?;
        let (width, height) = (size.width as u32, size.height as u32);
        if width == 0 || height == 0 {
            return Err(ImageError(format!("the image is {width}x{height} pixels")));
        }
        Ok(Self { format, width, height, hash: fnv1a(&bytes), bytes })
    }

    /// PNG or JPEG.
    pub fn format(&self) -> ImageFormat {
        self.format
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The encoded file.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// A 64-bit FNV-1a hash of the bytes: the same image always has the same hash, so
    /// renderers can share one texture between nodes and reloads.
    pub fn hash(&self) -> u64 {
        self.hash
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

impl PartialEq for ImageData {
    fn eq(&self, other: &Self) -> bool {
        // The hash rules out nearly every difference before the bytes are compared.
        self.hash == other.hash && self.bytes == other.bytes
    }
}

impl Eq for ImageData {}

impl fmt::Debug for ImageData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageData")
            .field("format", &self.format)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

/// On the wire: the format and size for reading at a glance, and the bytes as base64.
#[derive(Serialize, Deserialize)]
struct Wire {
    format: ImageFormat,
    width: u32,
    height: u32,
    bytes: String,
}

impl Serialize for ImageData {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Wire {
            format: self.format,
            width: self.width,
            height: self.height,
            bytes: base64::engine::general_purpose::STANDARD.encode(&self.bytes),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ImageData {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = Wire::deserialize(deserializer)?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(wire.bytes)
            .map_err(serde::de::Error::custom)?;
        // The header is read again rather than trusted.
        Self::from_bytes(bytes).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The smallest PNG header: signature, then an IHDR chunk for a `width` x `height` RGBA
    /// image. Enough for reading the size; not decodable.
    pub fn png_header(width: u32, height: u32) -> Vec<u8> {
        let mut b = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
        b.extend_from_slice(b"IHDR");
        b.extend_from_slice(&width.to_be_bytes());
        b.extend_from_slice(&height.to_be_bytes());
        b.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        b
    }

    /// A JPEG start, a baseline frame header for `width` x `height`, and an end.
    pub fn jpeg_header(width: u16, height: u16) -> Vec<u8> {
        let mut b = vec![0xff, 0xd8, 0xff, 0xc0, 0, 11, 8];
        b.extend_from_slice(&height.to_be_bytes());
        b.extend_from_slice(&width.to_be_bytes());
        b.extend_from_slice(&[1, 1, 0x11, 0, 0xff, 0xd9]);
        b
    }

    #[test]
    fn png_and_jpeg_headers_give_their_size() {
        let png = ImageData::from_bytes(png_header(640, 480)).expect("png");
        assert_eq!((png.format(), png.width(), png.height()), (ImageFormat::Png, 640, 480));
        let jpeg = ImageData::from_bytes(jpeg_header(32, 16)).expect("jpeg");
        assert_eq!((jpeg.format(), jpeg.width(), jpeg.height()), (ImageFormat::Jpeg, 32, 16));
    }

    #[test]
    fn other_bytes_are_refused_with_a_reason() {
        assert!(ImageData::from_bytes(b"hello".to_vec()).is_err());
        let gif = b"GIF89a\x01\x00\x01\x00\x00\x00\x00".to_vec();
        let error = ImageData::from_bytes(gif).expect_err("gif");
        assert!(error.to_string().contains("PNG or JPEG"), "{error}");
        assert!(ImageData::from_bytes(png_header(0, 4)).is_err());
    }

    #[test]
    fn equal_bytes_are_equal_images_with_equal_hashes() {
        let a = ImageData::from_bytes(png_header(2, 2)).expect("png");
        let b = ImageData::from_bytes(png_header(2, 2)).expect("png");
        let c = ImageData::from_bytes(png_header(2, 3)).expect("png");
        assert_eq!(a, b);
        assert_eq!(a.hash(), b.hash());
        assert_ne!(a, c);
        assert_ne!(a.hash(), c.hash());
    }

    #[test]
    fn images_travel_as_base64() {
        let image = ImageData::from_bytes(jpeg_header(5, 7)).expect("jpeg");
        let json = serde_json::to_string(&image).expect("encode");
        assert!(json.contains(r#""format":"Jpeg","width":5,"height":7"#), "{json}");
        let back: ImageData = serde_json::from_str(&json).expect("decode");
        assert_eq!(back, image);
        let bad = json.replace(r#""bytes":""#, r#""bytes":"!!"#);
        assert!(serde_json::from_str::<ImageData>(&bad).is_err());
    }
}
