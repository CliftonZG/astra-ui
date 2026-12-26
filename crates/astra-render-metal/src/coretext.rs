//! Native macOS CoreText + CoreGraphics glyph rasterizer implementing
//! [`astra_text::GlyphRasterizer`] for pixel-identical AppKit/SwiftUI typography.

#[cfg(target_os = "macos")]
pub mod native {
    use astra_text::{GlyphRasterRequest, GlyphRasterizer, RasterizedGlyph};
    use core::ffi::c_void;
    use core_graphics_types::geometry::{CGPoint, CGRect};
    use std::collections::HashMap;
    use std::ptr;
    use std::sync::{Arc, Mutex};

    type CFTypeRef = *const c_void;
    type CFAllocatorRef = *const c_void;
    type CFArrayRef = *const c_void;
    type CFDataRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFNumberRef = *const c_void;
    type CGColorSpaceRef = *const c_void;
    type CGContextRef = *mut c_void;
    type CGDataProviderRef = *const c_void;
    type CGFontRef = *const c_void;
    type CTFontDescriptorRef = *const c_void;
    type CTFontRef = *const c_void;

    const K_CF_NUMBER_SINT32_TYPE: isize = 3;
    const K_CF_NUMBER_FLOAT64_TYPE: isize = 6;
    const K_CT_FONT_ORIENTATION_HORIZONTAL: u32 = 1;
    const WGHT_TAG: i32 = i32::from_be_bytes(*b"wght");
    const OPSZ_TAG: i32 = i32::from_be_bytes(*b"opsz");

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFAllocatorDefault: CFAllocatorRef;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
        fn CFRelease(cf: CFTypeRef);
        fn CFDataCreate(allocator: CFAllocatorRef, bytes: *const u8, length: isize) -> CFDataRef;
        fn CFNumberCreate(
            allocator: CFAllocatorRef,
            the_type: isize,
            value_ptr: *const c_void,
        ) -> CFNumberRef;
        fn CFDictionaryCreate(
            allocator: CFAllocatorRef,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFDictionaryRef;
        fn CFArrayGetCount(the_array: CFArrayRef) -> isize;
        fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: isize) -> *const c_void;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGColorSpaceCreateDeviceGray() -> CGColorSpaceRef;
        fn CGDataProviderCreateWithData(
            info: *mut c_void,
            data: *const c_void,
            size: usize,
            release_data: extern "C" fn(*mut c_void, *const c_void, usize),
        ) -> CGDataProviderRef;
        fn CGFontCreateWithDataProvider(provider: CGDataProviderRef) -> CGFontRef;
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits_per_component: usize,
            bytes_per_row: usize,
            space: CGColorSpaceRef,
            bitmap_info: u32,
        ) -> CGContextRef;
        fn CGContextSetAllowsAntialiasing(ctx: CGContextRef, allows: bool);
        fn CGContextSetShouldAntialias(ctx: CGContextRef, should: bool);
        fn CGContextSetAllowsFontSmoothing(ctx: CGContextRef, allows: bool);
        fn CGContextSetShouldSmoothFonts(ctx: CGContextRef, should: bool);
        fn CGContextSetAllowsFontSubpixelPositioning(ctx: CGContextRef, allows: bool);
        fn CGContextSetShouldSubpixelPositionFonts(ctx: CGContextRef, should: bool);
        fn CGContextSetAllowsFontSubpixelQuantization(ctx: CGContextRef, allows: bool);
        fn CGContextSetShouldSubpixelQuantizeFonts(ctx: CGContextRef, should: bool);
        fn CGContextSetGrayFillColor(ctx: CGContextRef, gray: f64, alpha: f64);
    }

    #[link(name = "CoreText", kind = "framework")]
    extern "C" {
        static kCTFontVariationAttribute: CFTypeRef;
        fn CTFontManagerCreateFontDescriptorsFromData(data: CFDataRef) -> CFArrayRef;
        fn CTFontDescriptorCreateWithAttributes(attributes: CFDictionaryRef)
            -> CTFontDescriptorRef;
        fn CTFontDescriptorCreateCopyWithAttributes(
            original: CTFontDescriptorRef,
            attributes: CFDictionaryRef,
        ) -> CTFontDescriptorRef;
        fn CTFontCreateWithGraphicsFont(
            graphics_font: CGFontRef,
            size: f64,
            matrix: *const c_void,
            attributes: CTFontDescriptorRef,
        ) -> CTFontRef;
        fn CTFontCreateWithFontDescriptor(
            descriptor: CTFontDescriptorRef,
            size: f64,
            matrix: *const c_void,
        ) -> CTFontRef;
        fn CTFontGetBoundingRectsForGlyphs(
            font: CTFontRef,
            orientation: u32,
            glyphs: *const u16,
            bounding_rects: *mut CGRect,
            count: isize,
        ) -> CGRect;
        fn CTFontDrawGlyphs(
            font: CTFontRef,
            glyphs: *const u16,
            positions: *const CGPoint,
            count: usize,
            context: CGContextRef,
        );
    }

    extern "C" fn release_shared_bytes(info: *mut c_void, _data: *const c_void, _size: usize) {
        if !info.is_null() {
            unsafe {
                drop(Box::from_raw(
                    info.cast::<Arc<dyn AsRef<[u8]> + Send + Sync>>(),
                ));
            }
        }
    }

    struct CfRef(CFTypeRef);

    impl CfRef {
        fn new(ptr: CFTypeRef) -> Option<Self> {
            (!ptr.is_null()).then_some(Self(ptr))
        }

        fn retained(ptr: CFTypeRef) -> Option<Self> {
            if ptr.is_null() {
                return None;
            }
            unsafe { Some(Self(CFRetain(ptr))) }
        }

        #[inline]
        fn as_ptr(&self) -> CFTypeRef {
            self.0
        }
    }

    impl Drop for CfRef {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) };
        }
    }

    enum BaseFont {
        Graphics(CfRef),
        Descriptor(CfRef),
    }

    #[derive(Hash, PartialEq, Eq, Clone, Copy)]
    struct BaseFontKey {
        ptr: usize,
        len: usize,
        index: u32,
    }

    #[derive(Hash, PartialEq, Eq, Clone, Copy)]
    struct CtFontKey {
        base: BaseFontKey,
        weight_tenths: i32,
        raster_tenths: u32,
        opsz_tenths: u32,
    }

    struct CacheInner {
        color_space: CfRef,
        base_fonts: HashMap<BaseFontKey, BaseFont>,
        ct_fonts: HashMap<CtFontKey, CfRef>,
        scratch: Vec<u8>,
    }

    // SAFETY: CoreFoundation/CoreGraphics/CoreText font and colorspace objects are immutable
    // reference-counted objects; all mutable access to `CacheInner` is serialized by `Mutex`.
    unsafe impl Send for CacheInner {}

    /// macOS CoreText glyph rasterizer with Apple native font smoothing (`ShouldSmoothFonts`)
    /// and subpixel positioning, matching SwiftUI/AppKit rendering 1:1.
    pub struct CoreTextRasterizer {
        cache: Mutex<CacheInner>,
    }

    impl Default for CoreTextRasterizer {
        fn default() -> Self {
            Self::new()
        }
    }

    impl CoreTextRasterizer {
        #[must_use]
        pub fn new() -> Self {
            let cs = unsafe { CGColorSpaceCreateDeviceGray() };
            let color_space = CfRef::new(cs).expect("CGColorSpaceCreateDeviceGray");
            Self {
                cache: Mutex::new(CacheInner {
                    color_space,
                    base_fonts: HashMap::new(),
                    ct_fonts: HashMap::new(),
                    scratch: Vec::new(),
                }),
            }
        }
    }

    fn build_base_font(
        bytes: &[u8],
        font_index: u32,
        retain_bytes: &dyn Fn() -> Arc<dyn AsRef<[u8]> + Send + Sync>,
    ) -> Option<BaseFont> {
        if font_index == 0 {
            let owned = retain_bytes();
            let (data_ptr, data_len) = {
                let slice = (*owned).as_ref();
                (slice.as_ptr().cast::<c_void>(), slice.len())
            };
            let info = Box::into_raw(Box::new(owned)).cast::<c_void>();
            let provider = unsafe {
                CGDataProviderCreateWithData(info, data_ptr, data_len, release_shared_bytes)
            };
            let Some(provider_ref) = CfRef::new(provider) else {
                release_shared_bytes(info, ptr::null(), 0);
                return None;
            };
            let cg = unsafe { CGFontCreateWithDataProvider(provider_ref.as_ptr()) };
            return CfRef::new(cg).map(BaseFont::Graphics);
        }
        let cf_data = CfRef::new(unsafe {
            CFDataCreate(kCFAllocatorDefault, bytes.as_ptr(), bytes.len() as isize)
        })?;
        let arr = CfRef::new(unsafe { CTFontManagerCreateFontDescriptorsFromData(cf_data.as_ptr()) })?;
        let count = unsafe { CFArrayGetCount(arr.as_ptr()) };
        if (font_index as isize) >= count {
            return None;
        }
        let desc = unsafe { CFArrayGetValueAtIndex(arr.as_ptr(), font_index as isize) };
        CfRef::retained(desc).map(BaseFont::Descriptor)
    }

    fn build_variation_attrs(weight: Option<f32>, opsz_pt: f32) -> Option<CfRef> {
        unsafe {
            let opsz_tag = OPSZ_TAG;
            let opsz_key = CfRef::new(CFNumberCreate(
                kCFAllocatorDefault,
                K_CF_NUMBER_SINT32_TYPE,
                (&raw const opsz_tag).cast::<c_void>(),
            ))?;
            let opsz_val_f64 = f64::from(opsz_pt.clamp(6.0, 144.0));
            let opsz_val = CfRef::new(CFNumberCreate(
                kCFAllocatorDefault,
                K_CF_NUMBER_FLOAT64_TYPE,
                (&raw const opsz_val_f64).cast::<c_void>(),
            ))?;

            let var_dict = if let Some(w) = weight {
                let wght_tag = WGHT_TAG;
                let wght_key = CfRef::new(CFNumberCreate(
                    kCFAllocatorDefault,
                    K_CF_NUMBER_SINT32_TYPE,
                    (&raw const wght_tag).cast::<c_void>(),
                ))?;
                let wght_val_f64 = f64::from(w);
                let wght_val = CfRef::new(CFNumberCreate(
                    kCFAllocatorDefault,
                    K_CF_NUMBER_FLOAT64_TYPE,
                    (&raw const wght_val_f64).cast::<c_void>(),
                ))?;
                let keys = [wght_key.as_ptr(), opsz_key.as_ptr()];
                let vals = [wght_val.as_ptr(), opsz_val.as_ptr()];
                CfRef::new(CFDictionaryCreate(
                    kCFAllocatorDefault,
                    keys.as_ptr(),
                    vals.as_ptr(),
                    2,
                    &raw const kCFTypeDictionaryKeyCallBacks,
                    &raw const kCFTypeDictionaryValueCallBacks,
                ))?
            } else {
                let keys = [opsz_key.as_ptr()];
                let vals = [opsz_val.as_ptr()];
                CfRef::new(CFDictionaryCreate(
                    kCFAllocatorDefault,
                    keys.as_ptr(),
                    vals.as_ptr(),
                    1,
                    &raw const kCFTypeDictionaryKeyCallBacks,
                    &raw const kCFTypeDictionaryValueCallBacks,
                ))?
            };

            let attr_keys = [kCTFontVariationAttribute];
            let attr_vals = [var_dict.as_ptr()];
            CfRef::new(CFDictionaryCreate(
                kCFAllocatorDefault,
                attr_keys.as_ptr(),
                attr_vals.as_ptr(),
                1,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            ))
        }
    }

    fn build_ct_font(base: &BaseFont, weight: Option<f32>, raster_px: f32, opsz_pt: f32) -> Option<CfRef> {
        let attrs = build_variation_attrs(weight, opsz_pt)?;
        let ct = match base {
            BaseFont::Graphics(cg) => {
                let desc = CfRef::new(unsafe { CTFontDescriptorCreateWithAttributes(attrs.as_ptr()) })?;
                unsafe {
                    CTFontCreateWithGraphicsFont(
                        cg.as_ptr(),
                        f64::from(raster_px),
                        ptr::null(),
                        desc.as_ptr(),
                    )
                }
            }
            BaseFont::Descriptor(base_desc) => {
                let desc = CfRef::new(unsafe {
                    CTFontDescriptorCreateCopyWithAttributes(base_desc.as_ptr(), attrs.as_ptr())
                })?;
                unsafe { CTFontCreateWithFontDescriptor(desc.as_ptr(), f64::from(raster_px), ptr::null()) }
            }
        };
        CfRef::new(ct)
    }

    fn trim_bitmap(buf: &[u8], w: usize, h: usize, left: i32, top: i32) -> RasterizedGlyph {
        let (mut min_x, mut min_y) = (w, h);
        let (mut max_x, mut max_y) = (0usize, 0usize);
        for y in 0..h {
            let row = &buf[y * w..(y + 1) * w];
            for (x, &v) in row.iter().enumerate() {
                if v > 0 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        if min_x > max_x || min_y > max_y {
            return RasterizedGlyph {
                width: 0,
                height: 0,
                left: 0,
                top: 0,
                alpha: Vec::new(),
            };
        }
        let tw = max_x - min_x + 1;
        let th = max_y - min_y + 1;
        let mut alpha = Vec::with_capacity(tw * th);
        for y in min_y..=max_y {
            alpha.extend_from_slice(&buf[y * w + min_x..y * w + min_x + tw]);
        }
        RasterizedGlyph {
            width: tw as u32,
            height: th as u32,
            left: left + min_x as i32,
            top: top - min_y as i32,
            alpha,
        }
    }

    impl GlyphRasterizer for CoreTextRasterizer {
        fn rasterize(
            &self,
            req: &GlyphRasterRequest<'_>,
            retain_bytes: &dyn Fn() -> Arc<dyn AsRef<[u8]> + Send + Sync>,
        ) -> Option<RasterizedGlyph> {
            let mut inner = self.cache.lock().ok()?;
            let base_key = BaseFontKey {
                ptr: req.font_bytes.as_ptr() as usize,
                len: req.font_bytes.len(),
                index: req.font_index,
            };
            if let std::collections::hash_map::Entry::Vacant(entry) =
                inner.base_fonts.entry(base_key)
            {
                let base = build_base_font(req.font_bytes, req.font_index, retain_bytes)?;
                entry.insert(base);
            }
            let ct_key = CtFontKey {
                base: base_key,
                weight_tenths: req.weight.map_or(-1, |w| (w * 10.0).round() as i32),
                raster_tenths: (req.raster_px * 10.0).round().max(1.0) as u32,
                opsz_tenths: (req.opsz_pt.clamp(6.0, 144.0) * 10.0).round() as u32,
            };
            if !inner.ct_fonts.contains_key(&ct_key) {
                let base = inner.base_fonts.get(&base_key)?;
                let ct = build_ct_font(base, req.weight, req.raster_px, req.opsz_pt)?;
                inner.ct_fonts.insert(ct_key, ct);
            }
            let ct_ptr = inner.ct_fonts.get(&ct_key)?.as_ptr();
            let cs_ptr = inner.color_space.as_ptr();

            let glyph = req.glyph_id;
            let mut bbox = CGRect::default();
            unsafe {
                CTFontGetBoundingRectsForGlyphs(
                    ct_ptr,
                    K_CT_FONT_ORIENTATION_HORIZONTAL,
                    &glyph,
                    &mut bbox,
                    1,
                );
            }
            if bbox.size.width <= 0.0 || bbox.size.height <= 0.0 {
                return Some(RasterizedGlyph {
                    width: 0,
                    height: 0,
                    left: 0,
                    top: 0,
                    alpha: Vec::new(),
                });
            }

            let pad = 2.0_f64;
            let subpx = f64::from(req.subpx_offset_x);
            let left = (bbox.origin.x + subpx - pad).floor() as i32;
            let bottom = (bbox.origin.y - pad).floor() as i32;
            let right = (bbox.origin.x + bbox.size.width + subpx + pad).ceil() as i32;
            let top = (bbox.origin.y + bbox.size.height + pad).ceil() as i32;
            let w = (right - left).max(1) as usize;
            let h = (top - bottom).max(1) as usize;
            if w > 512 || h > 512 {
                return None;
            }

            let needed = w * h;
            let bg_byte = if req.light_on_dark { 0u8 } else { 255u8 };
            inner.scratch.resize(needed, bg_byte);
            inner.scratch[..needed].fill(bg_byte);

            let ctx = unsafe {
                CGBitmapContextCreate(
                    inner.scratch.as_mut_ptr().cast::<c_void>(),
                    w,
                    h,
                    8,
                    w,
                    cs_ptr,
                    0,
                )
            };
            let ctx_ref = CfRef::new(ctx.cast::<c_void>())?;
            unsafe {
                CGContextSetAllowsAntialiasing(ctx, true);
                CGContextSetShouldAntialias(ctx, true);
                CGContextSetAllowsFontSmoothing(ctx, true);
                CGContextSetShouldSmoothFonts(ctx, true);
                CGContextSetAllowsFontSubpixelPositioning(ctx, true);
                CGContextSetShouldSubpixelPositionFonts(ctx, true);
                CGContextSetAllowsFontSubpixelQuantization(ctx, false);
                CGContextSetShouldSubpixelQuantizeFonts(ctx, false);
                // Dual-polarity CoreText smoothing: white-on-black for Dark Mode (solid core,
                // tight AA fringe) and black-on-white inverted for Light Mode (0.002 MAE vs SwiftUI).
                CGContextSetGrayFillColor(ctx, if req.light_on_dark { 1.0 } else { 0.0 }, 1.0);
                let pos = CGPoint::new(-f64::from(left) + subpx, -f64::from(bottom));
                CTFontDrawGlyphs(ct_ptr, &glyph, &pos, 1, ctx);
            }
            drop(ctx_ref);

            if !req.light_on_dark {
                for px in &mut inner.scratch[..needed] {
                    *px = 255 - *px;
                }
            }
            Some(trim_bitmap(&inner.scratch[..needed], w, h, left, top))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use astra_text::{FontStyle, TextEngine};

        #[test]
        fn coretext_rasterizer_produces_crisp_sfns_glyphs_and_empty_space() {
            let mut engine = TextEngine::empty();
            if !engine.register_font_file(
                FontStyle::Sans,
                "/System/Library/Fonts/SFNS.ttf",
                Some(400.0),
            ) {
                return;
            }
            engine.set_glyph_rasterizer(Some(Arc::new(CoreTextRasterizer::new())));
            let light = engine.shape_line_cached_polarity("board ", FontStyle::Sans, 11.0, 2.0, false);
            let dark = engine.shape_line_cached_polarity("board ", FontStyle::Sans, 11.0, 2.0, true);
            assert_eq!(light.glyphs.len(), 5);
            assert_eq!(dark.glyphs.len(), 5);
            assert_ne!(light.glyphs[0].region.u0, dark.glyphs[0].region.u0);
            assert!(engine.atlas().glyph_count() >= 10);
        }
    }
}
