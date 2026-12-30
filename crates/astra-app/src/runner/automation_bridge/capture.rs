//! On-demand readback of the presented frame. No extra capture work on ordinary draws.
use astra_devtools::AutomationResponse;
use astra_render_software::RgbaCanvas;
use std::io::Write;
use std::path::Path;

pub(super) fn screenshot<B>(
    app: &mut crate::ManagedApp<B>,
    path: Option<String>,
    scale: Option<f32>,
) -> Result<AutomationResponse, String> {
    let backend = app
        .backend
        .as_mut()
        .ok_or("the window has no active renderer")?;
    let mut image = backend.capture_frame(&mut app.astra.text_engine)?;
    let pixels = u64::from(image.width) * u64::from(image.height);
    if pixels == 0 || pixels.checked_mul(4) != Some(image.pixels.len() as u64) {
        return Err(
            "renderer returned an invalid screenshot; supply one RGBA pixel per position".into(),
        );
    }
    if let Some(scale) = scale {
        image = scaled(image, app.size, scale)?;
    }
    if let Some(file) = &path {
        let bytes = match Path::new(file).extension().and_then(|ext| ext.to_str()) {
            Some("png") => image.to_png()?,
            Some("ppm") => image.to_ppm(),
            _ => return Err("choose a new .png or .ppm file for the screenshot".into()),
        };
        std::fs::File::create_new(file)
            .and_then(|mut output| output.write_all(&bytes))
            .map_err(|e| format!("could not save screenshot to {file}: {e}"))?;
    }
    Ok(AutomationResponse::Screenshot {
        width: image.width,
        height: image.height,
        pixel_hash: image.pixel_hash(),
        path,
    })
}

fn scaled(image: RgbaCanvas, size: (f32, f32), scale: f32) -> Result<RgbaCanvas, String> {
    let w = (size.0 * scale).round() as u32;
    let h = (size.1 * scale).round() as u32;
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 32 * 1024 * 1024 {
        return Err("choose a positive screenshot scale producing 1 to 33,554,432 pixels".into());
    }
    if (w, h) == (image.width, image.height) {
        return Ok(image);
    }
    let mut output = RgbaCanvas::new(w, h, [0; 4]);
    for (i, pixel) in output.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = i % w as usize * image.width as usize / w as usize;
        let y = i / w as usize * image.height as usize / h as usize;
        let start = (y * image.width as usize + x) * 4;
        pixel.copy_from_slice(&image.pixels[start..start + 4]);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling_uses_the_real_color_and_rejects_unbounded_output() {
        let image = || RgbaCanvas::new(1, 1, [123, 45, 67, 255]);
        let result = scaled(image(), (2., 2.), 2.).unwrap();
        assert_eq!((result.width, result.height), (4, 4));
        assert_eq!(&result.pixels[60..], &[123, 45, 67, 255]);
        assert!(scaled(image(), (2., 2.), f32::INFINITY).is_err());
    }
}
