//! macOS previews for rendered formats outside the built-in JPEG/PNG decoder.

use std::{ffi::c_void, path::Path, ptr};

use anyhow::{Context, Result, ensure};
use core_foundation::{
    base::{CFType, CFTypeRef, TCFType},
    boolean::CFBoolean,
    dictionary::{CFDictionary, CFDictionaryRef},
    number::CFNumber,
    string::{CFString, CFStringRef},
    url::{CFURL, CFURLRef},
};
use core_graphics::{
    color_space::{CGColorSpace, kCGColorSpaceSRGB},
    context::CGContext,
    geometry::{CGPoint, CGRect, CGSize},
    image::{CGImage, CGImageAlphaInfo},
    sys::{CGColorSpaceRef, CGContextRef, CGImageRef},
};
use foreign_types::ForeignType;
use image::RgbImage;

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImageSourceCreateThumbnailFromImageAlways: CFStringRef;
    static kCGImageSourceCreateThumbnailWithTransform: CFStringRef;
    static kCGImageSourceThumbnailMaxPixelSize: CFStringRef;

    fn CGImageSourceCreateWithURL(url: CFURLRef, options: CFDictionaryRef) -> CFTypeRef;
    fn CGImageSourceGetPrimaryImageIndex(source: CFTypeRef) -> usize;
    fn CGImageSourceCreateThumbnailAtIndex(
        source: CFTypeRef,
        index: usize,
        options: CFDictionaryRef,
    ) -> CGImageRef;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        color_space: CGColorSpaceRef,
        bitmap_info: u32,
    ) -> CGContextRef;
}

pub(super) fn load(path: &Path, max_edge: u32) -> Result<RgbImage> {
    let url = CFURL::from_path(path, false).context("could not create a file URL")?;
    // ImageIO returns owned CF objects; the Rust wrappers release them on drop.
    let thumbnail = unsafe {
        let source = CGImageSourceCreateWithURL(url.as_concrete_TypeRef(), ptr::null());
        ensure!(!source.is_null(), "macOS ImageIO could not open this image");
        let source = CFType::wrap_under_create_rule(source);
        let options = CFDictionary::from_CFType_pairs(&[
            (
                CFString::wrap_under_get_rule(kCGImageSourceCreateThumbnailFromImageAlways),
                CFBoolean::from(true).as_CFType(),
            ),
            (
                CFString::wrap_under_get_rule(kCGImageSourceCreateThumbnailWithTransform),
                CFBoolean::from(true).as_CFType(),
            ),
            (
                CFString::wrap_under_get_rule(kCGImageSourceThumbnailMaxPixelSize),
                CFNumber::from(i64::from(max_edge)).as_CFType(),
            ),
        ]);
        let source_ref = source.as_CFTypeRef();
        let image = CGImageSourceCreateThumbnailAtIndex(
            source_ref,
            CGImageSourceGetPrimaryImageIndex(source_ref),
            options.as_concrete_TypeRef(),
        );
        ensure!(!image.is_null(), "macOS ImageIO could not decode a composite preview");
        CGImage::from_ptr(image)
    };

    let (width, height) = (thumbnail.width(), thumbnail.height());
    ensure!(
        width > 0 && height > 0 && width.max(height) <= max_edge as usize,
        "macOS ImageIO returned an invalid preview size"
    );

    // Render into an 8-bit sRGB buffer for the same feature extractor as JPEGs.
    let space = CGColorSpace::create_with_name(unsafe { kCGColorSpaceSRGB })
        .context("could not create the sRGB color space")?;
    let stride = width.checked_mul(4).context("preview row is too large")?;
    let mut context = unsafe {
        let context = CGBitmapContextCreate(
            ptr::null_mut(),
            width,
            height,
            8,
            stride,
            space.as_ptr(),
            CGImageAlphaInfo::CGImageAlphaNoneSkipLast as u32,
        );
        ensure!(!context.is_null(), "could not allocate the preview bitmap");
        CGContext::from_ptr(context)
    };

    let rect = CGRect::new(&CGPoint::new(0.0, 0.0), &CGSize::new(width as f64, height as f64));
    context.draw_image(rect, &thumbnail);
    let rgb = context.data().chunks_exact(4).flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect();
    RgbImage::from_raw(width as u32, height as u32, rgb).context("invalid preview pixel buffer")
}
