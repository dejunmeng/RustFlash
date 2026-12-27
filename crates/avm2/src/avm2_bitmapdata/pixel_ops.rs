/// Parameters for a CPU DisplacementMapFilter (`applyFilter`), matching
/// Ruffle's `displacement_map.wgsl`.
#[derive(Clone, Debug, Default)]
pub struct DisplacementParams {
    /// Map bitmap `(width, height, premultiplied ARGB rows)`.
    pub map: Option<(u32, u32, Vec<u32>)>,
    pub map_point: (f64, f64),
    /// Bitmask channel selection: exactly 1 (red), 2 (green), 4 (blue) or
    /// 8 (alpha) displaces; anything else means zero displacement.
    pub component_x: u32,
    pub component_y: u32,
    pub scale_x: f64,
    pub scale_y: f64,
    /// "wrap", "clamp", "ignore" or "color".
    pub mode: String,
    pub color: u32,
    pub alpha: f64,
}

impl BitmapData {
    /// Build a BitmapData from straight 0xAARRGGBB pixels (used for embedded
    /// SWF bitmap assets). Input is premultiplied for internal storage;
    /// `pixels` must hold `width * height` entries.
    pub fn from_argb_pixels(
        width: u32,
        height: u32,
        transparent: bool,
        pixels: Vec<u32>,
    ) -> Result<BitmapData, BitmapDataError> {
        check_size(width, height)?;
        if pixels.len() != (width * height) as usize {
            return Err(BitmapDataError::InvalidBitmapData);
        }
        Ok(BitmapData {
            width,
            height,
            transparent,
            pixels: pixels
                .into_iter()
                .map(|pixel| premultiply_argb(pixel, transparent))
                .collect(),
            locked: false,
            disposed: false,
            identity: Rc::new(()),
        })
    }

    pub fn new(width: u32, height: u32, transparent: bool, fill_color: u32) -> Result<BitmapData, BitmapDataError> {
        check_size(width, height)?;
        let fill = premultiply_argb(fill_color, transparent);
        Ok(BitmapData {
            width,
            height,
            transparent,
            pixels: vec![fill; (width * height) as usize],
            locked: false,
            disposed: false,
            identity: Rc::new(()),
        })
    }

    /// BitmapData constructor after ActionScript version-dependent size
    /// validation has already been applied. Ruffle permits large single-row
    /// bitmap data (up to the FP 13+ limits) rather than capping each axis at
    /// 8192.
    pub fn new_runtime(
        width: u32,
        height: u32,
        transparent: bool,
        fill_color: u32,
    ) -> Result<BitmapData, BitmapDataError> {
        if width == 0
            || height == 0
            || width > 0x0666_6666
            || height > 0x0666_6666
            || width as u64 * height as u64 >= 0x2000_0000
        {
            return Err(BitmapDataError::InvalidBitmapData);
        }
        let fill = premultiply_argb(fill_color, transparent);
        Ok(BitmapData {
            width,
            height,
            transparent,
            pixels: vec![fill; (width * height) as usize],
            locked: false,
            disposed: false,
            identity: Rc::new(()),
        })
    }

    /// Coerce `f64` dimensions with ToUint32 before validating.
    pub fn new_from_numbers(
        width: f64,
        height: f64,
        transparent: bool,
        fill_color: u32,
    ) -> Result<BitmapData, BitmapDataError> {
        Self::new(to_u32(width), to_u32(height), transparent, fill_color)
    }

    /// Create from a `Rect` (integer-converted via round-to-even).
    pub fn from_rect(rect: &Rect, transparent: bool, fill_color: u32) -> Result<BitmapData, BitmapDataError> {
        let (_, _, width, height) = rect.to_int_rect();
        Self::new(
            width.max(0) as u32,
            height.max(0) as u32,
            transparent,
            fill_color,
        )
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed
    }

    pub fn is_locked(&self) -> bool {
        self.locked
    }

    pub fn width(&self) -> Result<u32, BitmapDataError> {
        if self.disposed {
            return Err(disposed());
        }
        Ok(self.width)
    }

    pub fn height(&self) -> Result<u32, BitmapDataError> {
        if self.disposed {
            return Err(disposed());
        }
        Ok(self.height)
    }

    /// Raw premultiplied 0xAARRGGBB pixels for GPU texture upload.
    pub fn gpu_premultiplied_pixels(&self) -> Option<&[u32]> {
        if self.disposed {
            None
        } else {
            Some(&self.pixels)
        }
    }

    pub fn transparent(&self) -> Result<bool, BitmapDataError> {
        if self.disposed {
            return Err(disposed());
        }
        Ok(self.transparent)
    }

    pub fn rect(&self) -> Result<Rect, BitmapDataError> {
        Ok(Rect::new(
            0.0,
            0.0,
            self.width()? as f64,
            self.height()? as f64,
        ))
    }

    fn check(&self) -> Result<(), BitmapDataError> {
        if self.disposed {
            return Err(disposed());
        }
        Ok(())
    }

    fn same_bitmap(&self, other: &BitmapData) -> bool {
        Rc::ptr_eq(&self.identity, &other.identity)
    }

    fn index(&self, x: u32, y: u32) -> Option<usize> {
        if x < self.width && y < self.height {
            Some((y * self.width + x) as usize)
        } else {
            None
        }
    }

    pub fn get_pixel32(&self, x: u32, y: u32) -> Result<u32, BitmapDataError> {
        self.check()?;
        let Some(i) = self.index(x, y) else {
            return Ok(0);
        };
        let pixel = self.pixels[i];
        Ok(if self.transparent {
            unpremultiply_argb(pixel)
        } else {
            pixel
        })
    }

    /// 24-bit straight RGB value; out-of-bounds returns 0.
    pub fn get_pixel(&self, x: u32, y: u32) -> Result<u32, BitmapDataError> {
        self.check()?;
        let Some(i) = self.index(x, y) else {
            return Ok(0);
        };
        Ok(unpremultiply_argb(self.pixels[i]) & 0x00FF_FFFF)
    }

    pub fn set_pixel32(&mut self, x: u32, y: u32, color: u32) -> Result<(), BitmapDataError> {
        self.check()?;
        if let Some(i) = self.index(x, y) {
            self.pixels[i] = premultiply_argb(color, self.transparent);
        }
        Ok(())
    }

    /// Preserve the existing alpha (opaque bitmaps use 0xFF).
    pub fn set_pixel(&mut self, x: u32, y: u32, color: u32) -> Result<(), BitmapDataError> {
        self.check()?;
        if let Some(i) = self.index(x, y) {
            let alpha = if self.transparent {
                self.pixels[i] & 0xFF00_0000
            } else {
                0xFF00_0000
            };
            self.pixels[i] = premultiply_argb(
                (color & 0x00FF_FFFF) | alpha,
                self.transparent,
            );
        }
        Ok(())
    }

    /// Raw pixel access for internal operations (bounds-checked
    /// by the caller).
    fn raw_get(&self, x: i32, y: i32) -> Option<u32> {
        if x < 0 || y < 0 {
            return None;
        }
        self.index(x as u32, y as u32).map(|i| self.pixels[i])
    }

    /// Write a straight public color through the premultiplied storage.
    fn raw_set(&mut self, x: i32, y: i32, pixel: u32) {
        if let Some(i) = self.index(x.max(0) as u32, y.max(0) as u32) {
            if x >= 0 && y >= 0 {
                self.pixels[i] = premultiply_argb(pixel, self.transparent);
            }
        }
    }

    /// Fill the intersection of `rect` with the bitmap using a straight
    /// 0xAARRGGBB color.
    pub fn fill_rect(&mut self, rect: &Rect, color: u32) -> Result<(), BitmapDataError> {
        self.check()?;
        let (x, y, w, h) = rect.to_int_rect();
        for yy in y..y + h {
            for xx in x..x + w {
                self.raw_set(xx, yy, color);
            }
        }
        Ok(())
    }

    /// Scroll in place using Ruffle's direction-sensitive copy semantics.
    /// Pixels exposed by the copy retain their previous values.
    pub fn scroll(&mut self, dx: i32, dy: i32) -> Result<(), BitmapDataError> {
        self.check()?;
        if (dx == 0 && dy == 0)
            || dx.unsigned_abs() >= self.width
            || dy.unsigned_abs() >= self.height
        {
            return Ok(());
        }
        let width = self.width as i64;
        let height = self.height as i64;
        let dx = dx as i64;
        let dy = dy as i64;
        let reverse_y = dy > 0;
        let reverse_x = dy == 0 && dx > 0;
        let y_from = if reverse_y { height - dy - 1 } else { -dy };
        let y_to = if reverse_y { -1 } else { height };
        let y_step = if reverse_y { -1 } else { 1 };
        let x_from = if reverse_x {
            width - dx - 1
        } else {
            (-dx).max(0)
        };
        let x_to = if reverse_x {
            -1
        } else {
            width.min(width - dx)
        };
        let x_step = if reverse_x { -1 } else { 1 };
        let mut src_y = y_from;
        while src_y != y_to {
            let mut src_x = x_from;
            while src_x != x_to {
                let dst_x = src_x + dx;
                let dst_y = src_y + dy;
                if src_x >= 0
                    && src_y >= 0
                    && src_x < width
                    && src_y < height
                    && dst_x >= 0
                    && dst_y >= 0
                    && dst_x < width
                    && dst_y < height
                {
                    let source_index = (src_y * width + src_x) as usize;
                    let dest_index = (dst_y * width + dst_x) as usize;
                    let color = self.pixels[source_index];
                    self.pixels[dest_index] = color;
                }
                src_x += x_step;
            }
            src_y += y_step;
        }
        Ok(())
    }

    pub fn clone_data(&mut self) -> Result<BitmapData, BitmapDataError> {
        self.check()?;
        let mut clone = BitmapData {
            width: self.width,
            height: self.height,
            transparent: self.transparent,
            pixels: self.pixels.clone(),
            locked: false,
            disposed: false,
            identity: Rc::new(()),
        };
        clone.disposed = false;
        Ok(clone)
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
        self.pixels = Vec::new();
    }

    pub fn lock(&mut self) -> Result<(), BitmapDataError> {
        self.check()?;
        self.locked = true;
        Ok(())
    }

    pub fn unlock(&mut self) -> Result<(), BitmapDataError> {
        self.check()?;
        self.locked = false;
        Ok(())
    }

    /// Write the intersection of `rect` into `out` as big-endian
    /// straight ARGB bytes (A, R, G, B), matching ByteArray order.
    pub fn get_pixels(&self, rect: &Rect, out: &mut Vec<u8>) -> Result<(), BitmapDataError> {
        self.check()?;
        let (x, y, w, h) = rect.to_int_rect();
        for yy in y..y + h {
            for xx in x..x + w {
                if let Some(pixel) = self.raw_get(xx, yy) {
                    let pixel = unpremultiply_argb(pixel);
                    out.push((pixel >> 24) as u8);
                    out.push((pixel >> 16) as u8);
                    out.push((pixel >> 8) as u8);
                    out.push(pixel as u8);
                }
            }
        }
        Ok(())
    }

    /// Read big-endian straight ARGB bytes from `input` into the
    /// intersection of `rect`. Only intersected pixels consume input.
    pub fn set_pixels(&mut self, rect: &Rect, input: &[u8]) -> Result<(), BitmapDataError> {
        self.check()?;
        let (x, y, w, h) = rect.to_int_rect();
        let x_min = x.max(0);
        let y_min = y.max(0);
        let x_max = x.saturating_add(w).min(self.width as i32);
        let y_max = y.saturating_add(h).min(self.height as i32);
        let mut cursor = 0usize;
        for yy in y_min..y_max {
            for xx in x_min..x_max {
                let a = input.get(cursor).copied().unwrap_or(0);
                let r = input.get(cursor + 1).copied().unwrap_or(0);
                let g = input.get(cursor + 2).copied().unwrap_or(0);
                let b = input.get(cursor + 3).copied().unwrap_or(0);
                cursor += 4;
                self.raw_set(
                    xx,
                    yy,
                    ((a as u32) << 24)
                        | ((r as u32) << 16)
                        | ((g as u32) << 8)
                        | b as u32,
                );
            }
        }
        Ok(())
    }

    pub fn get_vector(&self, rect: &Rect) -> Result<Vec<u32>, BitmapDataError> {
        self.check()?;
        let (x, y, w, h) = rect.to_int_rect();
        let mut out = Vec::new();
        for yy in y..y + h {
            for xx in x..x + w {
                if let Some(pixel) = self.raw_get(xx, yy) {
                    out.push(unpremultiply_argb(pixel));
                }
            }
        }
        Ok(out)
    }

    pub fn set_vector(&mut self, rect: &Rect, values: &[u32]) -> Result<(), BitmapDataError> {
        self.check()?;
        let (x, y, w, h) = rect.to_int_rect();
        let x_min = x.max(0);
        let y_min = y.max(0);
        let x_max = x.saturating_add(w).min(self.width as i32);
        let y_max = y.saturating_add(h).min(self.height as i32);
        let inter_w = x_max.saturating_sub(x_min).max(0) as usize;
        let inter_h = y_max.saturating_sub(y_min).max(0) as usize;
        let required = inter_w.saturating_mul(inter_h);
        if values.len() < required {
            return Err(BitmapDataError::IndexOutOfBounds);
        }
        let mut cursor = 0usize;
        for yy in y_min..y_max {
            for xx in x_min..x_max {
                let value = values[cursor];
                cursor += 1;
                self.raw_set(xx, yy, value);
            }
        }
        Ok(())
    }

    /// Copy `source_rect` from `source` to `dest_point` using Flash's
    /// copyPixels alpha and blending rules. Pixels are stored premultiplied;
    /// `alpha_source` optionally supplies a separate alpha coverage map.
    pub fn copy_pixels(
        &mut self,
        source: &BitmapData,
        source_rect: &Rect,
        dest_point: &Point,
        alpha_source: Option<&BitmapData>,
        alpha_point: Option<&Point>,
        merge_alpha: bool,
    ) -> Result<(), BitmapDataError> {
        self.check()?;
        source.check()?;
        if let Some(alpha) = alpha_source {
            alpha.check()?;
        }

        let (sx, sy, sw, sh) = source_rect.to_int_rect();
        let alpha_point = alpha_point.copied().unwrap_or(Point::new(0.0, 0.0));
        let alpha_source = match alpha_source {
            Some(alpha)
                if alpha.same_bitmap(source)
                    && to_i32(alpha_point.x) == sx
                    && to_i32(alpha_point.y) == sy =>
            {
                None
            }
            other => other,
        };
        let self_source = self.same_bitmap(source);

        if alpha_source.is_none() {
            let dest_bounds = PixelRegion::new(0, 0, self.width as i32, self.height as i32);
            let source_bounds = PixelRegion::new(0, 0, source.width as i32, source.height as i32);
            let (dest_region, source_region) = clamp_with_intersection(
                dest_bounds,
                (to_i32(dest_point.x), to_i32(dest_point.y)),
                source_bounds,
                (sx, sy),
                (sw, sh),
            );
            if dest_region.is_empty() || source_region.is_empty() {
                return Ok(());
            }
            // copy_on_cpu disables blending for an opaque source.
            let blend = ((source.transparent && !self.transparent) || merge_alpha)
                && source.transparent;
            if self_source {
                self.copy_pixels_self_region(source_region, dest_region, blend);
            } else {
                for y in 0..dest_region.height() {
                    for x in 0..dest_region.width() {
                        let src_x = source_region.x_min + x as i32;
                        let src_y = source_region.y_min + y as i32;
                        let dst_x = dest_region.x_min + x as i32;
                        let dst_y = dest_region.y_min + y as i32;
                        let Some(src_pixel) = source.raw_get(src_x, src_y) else {
                            continue;
                        };
                        let i = (dst_y as u32 * self.width + dst_x as u32) as usize;
                        self.pixels[i] = if blend {
                            let mut color = blend_over_premul(self.pixels[i], src_pixel);
                            if !self.transparent {
                                color |= 0xFF00_0000;
                            }
                            color
                        } else if self.transparent || !source.transparent {
                            src_pixel
                        } else {
                            let straight = unpremultiply_argb(src_pixel);
                            premultiply_argb(straight | 0xFF00_0000, false)
                        };
                    }
                }
            }
            return Ok(());
        }

        // copy_pixels_with_alpha_source has its own blend condition and uses
        // floating-point un-premultiplication for its intermediate color.
        let alpha_blend = merge_alpha || !self.transparent;
        let self_alpha = alpha_source.map(|alpha| self.same_bitmap(alpha)).unwrap_or(false);
        let dx = to_i32(dest_point.x);
        let dy = to_i32(dest_point.y);
        let apx = to_i32(alpha_point.x);
        let apy = to_i32(alpha_point.y);
        for yy in 0..sh {
            for xx in 0..sw {
                let src_x = sx.saturating_add(xx);
                let src_y = sy.saturating_add(yy);
                let dst_x = dx.saturating_add(xx);
                let dst_y = dy.saturating_add(yy);
                if dst_x < 0 || dst_y < 0 || dst_x as u32 >= self.width || dst_y as u32 >= self.height {
                    continue;
                }
                let src_pixel = if self_source {
                    if src_x < 0 || src_y < 0 || src_x as u32 >= self.width || src_y as u32 >= self.height {
                        continue;
                    }
                    Some(self.pixels[(src_y as u32 * self.width + src_x as u32) as usize])
                } else {
                    source.raw_get(src_x, src_y)
                };
                let Some(src_pixel) = src_pixel else {
                    continue;
                };
                let source_alpha = (src_pixel >> 24) & 0xFF;
                let alpha_x = xx.saturating_add(apx);
                let alpha_y = yy.saturating_add(apy);
                let alpha_pixel = if self_alpha {
                    let Some(alpha) = alpha_source else {
                        continue;
                    };
                    if alpha_x < 0
                        || alpha_y < 0
                        || alpha_x as u32 >= alpha.width
                        || alpha_y as u32 >= alpha.height
                    {
                        continue;
                    }
                    Some(self.pixels[(alpha_y as u32 * self.width + alpha_x as u32) as usize])
                } else if let Some(alpha) = alpha_source {
                    alpha.raw_get(alpha_x, alpha_y)
                } else {
                    None
                };
                let Some(alpha_pixel) = alpha_pixel else {
                    continue;
                };
                let a = (alpha_pixel >> 24) & 0xFF;
                let final_alpha = if a == 255 {
                    source_alpha
                } else {
                    (a * source_alpha) >> 8
                };
                let straight = unpremultiply_argb_alpha_source(src_pixel);
                let intermediate = premultiply_argb(
                    (straight & 0x00FF_FFFF) | (final_alpha << 24),
                    true,
                );
                let i = (dst_y as u32 * self.width + dst_x as u32) as usize;
                self.pixels[i] = if alpha_blend {
                    blend_over_premul(self.pixels[i], intermediate)
                } else {
                    intermediate
                };
            }
        }
        Ok(())
    }

    fn copy_pixels_self_region(
        &mut self,
        source_region: PixelRegion,
        dest_region: PixelRegion,
        blend: bool,
    ) {
        if !blend && source_region == dest_region {
            return;
        }
        let reverse = (dest_region.y_min as i64 - source_region.y_min as i64) >= 0
            && (dest_region.x_min as i64 - source_region.x_min as i64) >= 0;
        if blend {
            let mut blend_pixel = |x: usize, y: usize| {
                let src_x = source_region.x_min + x as i32;
                let src_y = source_region.y_min + y as i32;
                let dst_x = dest_region.x_min + x as i32;
                let dst_y = dest_region.y_min + y as i32;
                let src = (src_y as u32 * self.width + src_x as u32) as usize;
                let dst = (dst_y as u32 * self.width + dst_x as u32) as usize;
                let color = blend_over_premul(self.pixels[dst], self.pixels[src]);
                self.pixels[dst] = color;
            };
            if reverse {
                for y in (0..dest_region.height()).rev() {
                    for x in (0..dest_region.width()).rev() {
                        blend_pixel(x, y);
                    }
                }
            } else {
                for y in 0..dest_region.height() {
                    for x in 0..dest_region.width() {
                        blend_pixel(x, y);
                    }
                }
            }
        } else if reverse {
            for y in (0..dest_region.height()).rev() {
                self.copy_pixels_self_row(source_region, dest_region, y);
            }
        } else {
            for y in 0..dest_region.height() {
                self.copy_pixels_self_row(source_region, dest_region, y);
            }
        }
    }

    fn copy_pixels_self_row(
        &mut self,
        source_region: PixelRegion,
        dest_region: PixelRegion,
        y: usize,
    ) {
        let width = dest_region.width();
        if width == 0 {
            return;
        }
        let src_start = (source_region.x_min as usize
            + (source_region.y_min as usize + y) * self.width as usize) as usize;
        let dst_start = (dest_region.x_min as usize
            + (dest_region.y_min as usize + y) * self.width as usize) as usize;
        self.pixels.copy_within(src_start..src_start + width, dst_start);
    }

    /// Copy a single channel from `source` into this bitmap.
    pub fn copy_channel(
        &mut self,
        source: &BitmapData,
        source_rect: &Rect,
        dest_point: &Point,
        source_channel: u32,
        dest_channel: u32,
    ) -> Result<(), BitmapDataError> {
        self.check()?;
        source.check()?;
        if !matches!(source_channel, BitmapDataChannel::RED | BitmapDataChannel::GREEN | BitmapDataChannel::BLUE | BitmapDataChannel::ALPHA)
            || !matches!(dest_channel, BitmapDataChannel::RED | BitmapDataChannel::GREEN | BitmapDataChannel::BLUE | BitmapDataChannel::ALPHA)
        {
            return Err(BitmapDataError::InvalidChannel(source_channel | dest_channel));
        }
        let (sx, sy, sw, sh) = source_rect.to_int_rect();
        let dx = to_i32(dest_point.x);
        let dy = to_i32(dest_point.y);
        for yy in 0..sh {
            for xx in 0..sw {
                let Some(src_pixel) = source.raw_get(sx + xx, sy + yy) else {
                    continue;
                };
                let dst_x = dx + xx;
                let dst_y = dy + yy;
                if dst_x < 0 || dst_y < 0 || dst_x as u32 >= self.width || dst_y as u32 >= self.height {
                    continue;
                }
                let i = (dst_y as u32 * self.width + dst_x as u32) as usize;
                let original = unpremultiply_argb(self.pixels[i]);
                let source_color = unpremultiply_argb(src_pixel);
                let value = channel_value(source_color, source_channel);
                let result = set_channel(original, dest_channel, value);
                self.pixels[i] = premultiply_argb(result, self.transparent);
            }
        }
        Ok(())
    }

    /// Apply a colour transform to the intersection of `rect`.
    pub fn color_transform(&mut self, rect: &Rect, transform: &ColorTransformParams) -> Result<(), BitmapDataError> {
        self.check()?;
        let (x, y, w, h) = rect.to_int_rect();
        for yy in y..y + h {
            for xx in x..x + w {
                if let Some(i) = self.index(xx.max(0) as u32, yy.max(0) as u32) {
                    if xx >= 0 && yy >= 0 {
                        let straight = unpremultiply_argb(self.pixels[i]);
                        let transformed = transform.apply(straight);
                        self.pixels[i] = premultiply_argb(transformed, self.transparent);
                    }
                }
            }
        }
        Ok(())
    }

    /// Compare with `source`: `-1` if this sorts before it,
    /// `0` if identical, `1` if after (first differing pixel,
    /// dimensions first).
    pub fn compare(&self, source: &BitmapData) -> Result<i32, BitmapDataError> {
        self.check()?;
        source.check()?;
        if self.width != source.width {
            return Ok(if self.width < source.width { -1 } else { 1 });
        }
        if self.height != source.height {
            return Ok(if self.height < source.height { -1 } else { 1 });
        }
        for (own, other) in self.pixels.iter().zip(source.pixels.iter()) {
            if own != other {
                return Ok(if own < other { -1 } else { 1 });
            }
        }
        Ok(0)
    }

    pub fn hit_test(&self, x: i32, y: i32, hit_on: HitTestType) -> Result<bool, BitmapDataError> {
        self.check()?;
        match self.raw_get(x, y) {
            None => Ok(false),
            Some(pixel) => Ok(match hit_on {
                HitTestType::Bitmap => pixel != 0,
                HitTestType::Text => (pixel >> 24) != 0,
            }),
        }
    }

    pub fn hit_test_rect(&self, rect: &Rect, hit_on: HitTestType) -> Result<bool, BitmapDataError> {
        self.check()?;
        let (x, y, w, h) = rect.to_int_rect();
        for yy in y..y + h {
            for xx in x..x + w {
                if self.hit_test(xx, yy, hit_on)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Flood-fill the connected region of the pixel at
    /// `(x, y)` (exact match) with `color`.
    pub fn flood_fill(&mut self, x: u32, y: u32, color: u32) -> Result<(), BitmapDataError> {
        self.check()?;
        let Some(start) = self.index(x, y) else {
            return Ok(());
        };
        let target = self.pixels[start];
        let fill = premultiply_argb(
            0xFF00_0000 | (color & 0x00FF_FFFF),
            self.transparent,
        );
        if target == fill {
            return Ok(());
        }
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            if self.pixels[i] != target {
                continue;
            }
            self.pixels[i] = fill;
            let px = (i as u32 % self.width) as i32;
            let py = (i as u32 / self.width) as i32;
            for (nx, ny) in [(px - 1, py), (px + 1, py), (px, py - 1), (px, py + 1)] {
                if let Some(n) = self.index(nx.max(0) as u32, ny.max(0) as u32) {
                    if nx >= 0 && ny >= 0 {
                        stack.push(n);
                    }
                }
            }
        }
        Ok(())
    }

    /// Ruffle-compatible threshold operation. The comparison uses the raw
    /// premultiplied source pixel masked by `mask`; the return value counts
    /// only pixels for which the operation matched.
    pub fn threshold(
        &mut self,
        source: &BitmapData,
        source_rect: &Rect,
        dest_point: &Point,
        operation: u32,
        threshold: u32,
        color: u32,
        mask: u32,
        copy_source: bool,
    ) -> Result<u32, BitmapDataError> {
        self.check()?;
        source.check()?;
        if operation > 5 {
            return Err(BitmapDataError::InvalidThresholdOperation(operation));
        }
        let (sx, sy, sw, sh) = source_rect.to_int_rect();
        let dest_bounds = PixelRegion::new(0, 0, self.width as i32, self.height as i32);
        let source_bounds = PixelRegion::new(0, 0, source.width as i32, source.height as i32);
        let (dest_region, source_region) = clamp_with_intersection(
            dest_bounds,
            (to_i32(dest_point.x), to_i32(dest_point.y)),
            source_bounds,
            (sx, sy),
            (sw, sh),
        );
        if dest_region.is_empty() || source_region.is_empty() {
            return Ok(0);
        }
        let self_source = self.same_bitmap(source);
        let masked_threshold = threshold & mask;
        let mut modified = 0u32;
        for y in 0..dest_region.height() {
            for x in 0..dest_region.width() {
                let dst_x = dest_region.x_min + x as i32;
                let dst_y = dest_region.y_min + y as i32;
                let src_x = source_region.x_min + x as i32;
                let src_y = source_region.y_min + y as i32;
                let src_pixel = if self_source {
                    self.pixels[(src_y as u32 * self.width + src_x as u32) as usize]
                } else {
                    let Some(pixel) = source.raw_get(src_x, src_y) else {
                        continue;
                    };
                    pixel
                };
                let dest_index = (dst_y as u32 * self.width + dst_x as u32) as usize;
                if threshold_holds(operation, src_pixel & mask, masked_threshold) {
                    modified += 1;
                    // Ruffle intentionally premultiplies with transparency=true
                    // even when the destination bitmap is opaque.
                    self.pixels[dest_index] = premultiply_argb(color, true);
                } else if copy_source {
                    self.pixels[dest_index] = src_pixel;
                }
            }
        }
        Ok(modified)
    }

    /// Blend the requested source region into this bitmap using Ruffle's
    /// 0..256 channel multipliers and integer arithmetic on straight colors.
    pub fn merge(
        &mut self,
        source: &BitmapData,
        source_rect: &Rect,
        dest_point: &Point,
        red_mult: u32,
        green_mult: u32,
        blue_mult: u32,
        alpha_mult: u32,
    ) -> Result<(), BitmapDataError> {
        self.check()?;
        source.check()?;
        let (sx, sy, sw, sh) = source_rect.to_int_rect();
        let dest_bounds = PixelRegion::new(0, 0, self.width as i32, self.height as i32);
        let source_bounds = PixelRegion::new(0, 0, source.width as i32, source.height as i32);
        let (dest_region, source_region) = clamp_with_intersection(
            dest_bounds,
            (to_i32(dest_point.x), to_i32(dest_point.y)),
            source_bounds,
            (sx, sy),
            (sw, sh),
        );
        if dest_region.is_empty() || source_region.is_empty() {
            return Ok(());
        }
        let self_source = self.same_bitmap(source);
        let red_mult = red_mult.min(256);
        let green_mult = green_mult.min(256);
        let blue_mult = blue_mult.min(256);
        let alpha_mult = alpha_mult.min(256);
        for y in 0..dest_region.height() {
            for x in 0..dest_region.width() {
                let dst_x = dest_region.x_min + x as i32;
                let dst_y = dest_region.y_min + y as i32;
                let src_x = source_region.x_min + x as i32;
                let src_y = source_region.y_min + y as i32;
                let other_raw = if self_source {
                    self.pixels[(src_y as u32 * self.width + src_x as u32) as usize]
                } else {
                    let Some(pixel) = source.raw_get(src_x, src_y) else {
                        continue;
                    };
                    pixel
                };
                let dest_index = (dst_y as u32 * self.width + dst_x as u32) as usize;
                let own = unpremultiply_argb(self.pixels[dest_index]);
                let other = unpremultiply_argb(other_raw);
                let blend = |channel: u32, mult: u32| {
                    let source_channel = (other >> channel) & 0xFF;
                    let dest_channel = (own >> channel) & 0xFF;
                    (source_channel * mult + dest_channel * (256 - mult)) / 256
                };
                let mixed = (blend(24, alpha_mult) << 24)
                    | (blend(16, red_mult) << 16)
                    | (blend(8, green_mult) << 8)
                    | blend(0, blue_mult);
                self.pixels[dest_index] = premultiply_argb(mixed, self.transparent);
            }
        }
        Ok(())
    }

    /// Compatibility wrapper for the original single-palette API. The same
    /// lookup array is applied independently to R, G and B, with each
    /// entry masked to its own channel before combining; alpha is identity.
    /// Use `palette_map_channels` for the full AS3 signature.
    pub fn palette_map(&mut self, source: &BitmapData, palette: &[u32]) -> Result<(), BitmapDataError> {
        self.check()?;
        source.check()?;
        let rect = Rect::new(0.0, 0.0, source.width as f64, source.height as f64);
        let red: Vec<u32> = palette.iter().map(|entry| entry & 0x00FF_0000).collect();
        let green: Vec<u32> = palette.iter().map(|entry| entry & 0x0000_FF00).collect();
        let blue: Vec<u32> = palette.iter().map(|entry| entry & 0x0000_00FF).collect();
        self.palette_map_channels(
            source,
            &rect,
            &Point::new(0.0, 0.0),
            Some(&red),
            Some(&green),
            Some(&blue),
            None,
        )
    }

    /// AS3 `paletteMap`: map each straight source channel through its own
    /// lookup array, then combine the four entries with wrapping u32 addition.
    /// `None` is an identity mapping; a short `Some` array yields zero for
    /// missing entries. The source and destination rectangles are clipped.
    pub fn palette_map_channels(
        &mut self,
        source: &BitmapData,
        source_rect: &Rect,
        dest_point: &Point,
        red: Option<&[u32]>,
        green: Option<&[u32]>,
        blue: Option<&[u32]>,
        alpha: Option<&[u32]>,
    ) -> Result<(), BitmapDataError> {
        self.check()?;
        source.check()?;
        let sx = source_rect.x.floor() as i32;
        let sy = source_rect.y.floor() as i32;
        let sw = source_rect.width.ceil() as i32;
        let sh = source_rect.height.ceil() as i32;
        let dx = to_i32(dest_point.x);
        let dy = to_i32(dest_point.y);
        let snapshot = if std::ptr::eq(self as *const BitmapData, source as *const BitmapData) {
            Some(self.pixels.clone())
        } else {
            None
        };
        let map_entry = |array: Option<&[u32]>, index: u8, shift: u32| -> u32 {
            match array {
                Some(values) => values.get(index as usize).copied().unwrap_or(0),
                None => (index as u32) << shift,
            }
        };
        for yy in 0..sh {
            for xx in 0..sw {
                let src_x = sx.saturating_add(xx);
                let src_y = sy.saturating_add(yy);
                let dst_x = dx.saturating_add(xx);
                let dst_y = dy.saturating_add(yy);
                if dst_x < 0 || dst_y < 0 || dst_x as u32 >= self.width || dst_y as u32 >= self.height {
                    continue;
                }
                let src_pixel = if let Some(pixels) = &snapshot {
                    if src_x < 0 || src_y < 0 || src_x as u32 >= source.width || src_y as u32 >= source.height {
                        continue;
                    }
                    Some(pixels[(src_y as u32 * source.width + src_x as u32) as usize])
                } else {
                    source.raw_get(src_x, src_y)
                };
                let Some(src_pixel) = src_pixel else {
                    continue;
                };
                let src = unpremultiply_argb(src_pixel);
                let sum = map_entry(red, ((src >> 16) & 0xFF) as u8, 16)
                    .wrapping_add(map_entry(green, ((src >> 8) & 0xFF) as u8, 8))
                    .wrapping_add(map_entry(blue, (src & 0xFF) as u8, 0))
                    .wrapping_add(map_entry(alpha, (src >> 24) as u8, 24));
                let i = (dst_y as u32 * self.width + dst_x as u32) as usize;
                self.pixels[i] = premultiply_argb(sum, self.transparent);
            }
        }
        Ok(())
    }

    /// Compatibility wrapper for the existing noise API. AS3's default
    /// seed is zero; use `noise_seeded` when a seed is available.
    pub fn noise(
        &mut self,
        low: u32,
        high: u32,
        channel_options: u32,
        gray: bool,
        unique: bool,
    ) -> Result<(), BitmapDataError> {
        let low = low as u8;
        let high = high as u8;
        self.noise_seeded(0, low, high, channel_options, gray, unique)
    }

    /// Ruffle-compatible seeded noise using the Lehmer PRNG. Channel bits
    /// are RED=1, GREEN=2, BLUE=4, ALPHA=8. `unique` is retained for API
    /// compatibility and intentionally has no effect, as in Ruffle noise.
    pub fn noise_seeded(
        &mut self,
        seed: i32,
        low: u8,
        high: u8,
        channel_options: u32,
        gray: bool,
        _unique: bool,
    ) -> Result<(), BitmapDataError> {
        self.check()?;
        let true_seed = if seed <= 0 {
            seed.wrapping_neg().wrapping_add(1) as u32
        } else {
            seed as u32
        };
        let mut rng = LehmerRng::with_seed(true_seed);
        for pixel in &mut self.pixels {
            let color = if gray {
                let gray = rng.random_range(low, high);
                let alpha = if self.transparent && channel_options & BitmapDataChannel::ALPHA != 0 {
                    rng.random_range(low, high)
                } else {
                    255
                };
                ((alpha as u32) << 24) | ((gray as u32) << 16) | ((gray as u32) << 8) | gray as u32
            } else {
                let r = if channel_options & BitmapDataChannel::RED != 0 {
                    rng.random_range(low, high)
                } else {
                    0
                };
                let g = if channel_options & BitmapDataChannel::GREEN != 0 {
                    rng.random_range(low, high)
                } else {
                    0
                };
                let b = if channel_options & BitmapDataChannel::BLUE != 0 {
                    rng.random_range(low, high)
                } else {
                    0
                };
                let a = if self.transparent && channel_options & BitmapDataChannel::ALPHA != 0 {
                    rng.random_range(low, high)
                } else {
                    255
                };
                ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32
            };
            *pixel = premultiply_argb(color, self.transparent);
        }
        Ok(())
    }

    /// Deterministic value-noise Perlin approximation: a
    /// seeded lattice hash with bilinear interpolation, summed
    /// over octaves (amplitude halves, frequency doubles),
    /// with linear `fade_in`/`fade_out` ramps. Output is
    /// scaled into `[0, 255]` per selected channel.
    pub fn perlin_noise(
        &mut self,
        base_x: f64,
        base_y: f64,
        num_octaves: i32,
        seed: u32,
        channel_options: u32,
        fade_in: f64,
        fade_out: f64,
        direction: u32,
        _use_noise_floor: bool,
    ) -> Result<(), BitmapDataError> {
        self.check()?;
        let octaves = num_octaves.max(0) as usize;
        for y in 0..self.height {
            for x in 0..self.width {
                let mut value = 0.0f64;
                let mut amplitude = 1.0f64;
                let mut frequency = 1.0f64;
                for _ in 0..octaves {
                    value += amplitude
                        * value_noise(
                            (x as f64 + 0.5) * base_x * frequency,
                            (y as f64 + 0.5) * base_y * frequency,
                            seed ^ (frequency as u32),
                        );
                    amplitude *= 0.5;
                    frequency *= 2.0;
                }
                let max = 2.0f64.powi(octaves as i32) - 1.0;
                let mut t = if octaves == 0 {
                    0.0
                } else {
                    value / max
                };
                match direction {
                    PerlinNoiseDirection::X_AXIS => {
                        t *= fade_ramp(x as f64 / self.width.max(1) as f64, fade_in, fade_out);
                    }
                    PerlinNoiseDirection::Y_AXIS => {
                        t *= fade_ramp(y as f64 / self.height.max(1) as f64, fade_in, fade_out);
                    }
                    _ => {
                        t *= fade_ramp(x as f64 / self.width.max(1) as f64, fade_in, fade_out);
                        t *= fade_ramp(y as f64 / self.height.max(1) as f64, fade_in, fade_out);
                    }
                }
                let byte = clamp_byte(t * 255.0);
                let i = (y * self.width + x) as usize;
                self.pixels[i] = apply_noise_byte(self.pixels[i], byte, channel_options);
            }
        }
        Ok(())
    }

    /// Rasterize `source` (another `BitmapData`) into this
    /// bitmap through the affine `matrix`, nearest-neighbour
    /// sampling with inverse mapping, Normal alpha compositing.
    /// Self-draw snapshots the source first.
    pub fn draw(
        &mut self,
        source: &BitmapData,
        matrix: &AffineMatrix,
        color_transform: Option<&ColorTransformParams>,
        blend: BlendMode,
        clip_rect: Option<&Rect>,
    ) -> Result<(), BitmapDataError> {
        self.draw_impl(source, matrix, color_transform, blend, clip_rect, false)
    }

    /// Draw a Bitmap/DisplayObject source. Alpha and erase use the GPU
    /// destination-in/destination-out formulas; raw `draw` above is a no-op
    /// for those two modes, matching Ruffle's BitmapData-source fast path.
    pub fn draw_bitmap_display(
        &mut self,
        source: &BitmapData,
        matrix: &AffineMatrix,
        color_transform: Option<&ColorTransformParams>,
        blend: BlendMode,
        clip_rect: Option<&Rect>,
    ) -> Result<(), BitmapDataError> {
        self.draw_impl(source, matrix, color_transform, blend, clip_rect, true)
    }

    fn draw_impl(
        &mut self,
        source: &BitmapData,
        matrix: &AffineMatrix,
        color_transform: Option<&ColorTransformParams>,
        blend: BlendMode,
        clip_rect: Option<&Rect>,
        display_source: bool,
    ) -> Result<(), BitmapDataError> {
        self.check()?;
        source.check()?;
        let snapshot: Vec<u32> = if self.same_bitmap(source) {
            self.pixels.clone()
        } else {
            Vec::new()
        };
        let det = matrix.a * matrix.d - matrix.c * matrix.b;
        if det == 0.0 {
            return Ok(());
        }
        let (clip_x, clip_y, clip_w, clip_h) = match clip_rect {
            Some(rect) => rect.to_int_rect(),
            None => (0, 0, self.width as i32, self.height as i32),
        };
        for dy in 0..clip_h {
            for dx in 0..clip_w {
                let x = clip_x + dx;
                let y = clip_y + dy;
                if x < 0 || y < 0 || x as u32 >= self.width || y as u32 >= self.height {
                    continue;
                }
                // Inverse map: dest -> source.
                let inv_a = matrix.d / det;
                let inv_b = -matrix.b / det;
                let inv_c = -matrix.c / det;
                let inv_d = matrix.a / det;
                let sx = inv_a * (x as f64 - matrix.tx) + inv_c * (y as f64 - matrix.ty);
                let sy = inv_b * (x as f64 - matrix.tx) + inv_d * (y as f64 - matrix.ty);
                let src_x = sx.floor() as i32;
                let src_y = sy.floor() as i32;
                let src_pixel = if snapshot.is_empty() {
                    source.raw_get(src_x, src_y)
                } else {
                    if src_x < 0 || src_y < 0 || src_x as u32 >= source.width || src_y as u32 >= source.height
                    {
                        None
                    } else {
                        Some(snapshot[(src_y as u32 * source.width + src_x as u32) as usize])
                    }
                };
                if let Some(mut pixel) = src_pixel {
                    if let Some(transform) = color_transform {
                        let straight = unpremultiply_argb(pixel);
                        pixel = premultiply_argb(
                            transform.apply(straight),
                            source.transparent,
                        );
                    }
                    let i = (y as u32 * self.width + x as u32) as usize;
                    let dest = self.pixels[i];
                    self.pixels[i] = draw_blend_pixel(
                        dest,
                        pixel,
                        blend,
                        display_source,
                        !self.transparent,
                    );
                }
            }
        }
        Ok(())
    }

    /// `drawWithQuality`: identical CPU rasterization; the
    /// quality hint only affects GPU smoothing in Flash.
    pub fn draw_with_quality(
        &mut self,
        source: &BitmapData,
        matrix: &AffineMatrix,
        color_transform: Option<&ColorTransformParams>,
        blend: BlendMode,
        clip_rect: Option<&Rect>,
        _quality: Smoothness,
    ) -> Result<(), BitmapDataError> {
        self.draw(source, matrix, color_transform, blend, clip_rect)
    }

    #[inline]
    fn displacement_channel(px: u32, component: u32) -> f64 {
        match component {
            1 => f64::from((px >> 16) & 0xFF),
            2 => f64::from((px >> 8) & 0xFF),
            4 => f64::from(px & 0xFF),
            8 => f64::from((px >> 24) & 0xFF),
            _ => 128.0, // zero displacement
        }
    }

    /// Bilinear sample of stored premultiplied ARGB pixels; `repeat` wraps,
    /// otherwise samples clamp to the edge.
    fn sample_bilinear_argb(
        pixels: &[u32],
        width: u32,
        height: u32,
        x: f64,
        y: f64,
        repeat: bool,
    ) -> u32 {
        let fetch = |ix: i64, iy: i64| -> [f64; 4] {
            let (ix, iy) = if repeat {
                (
                    ix.rem_euclid(i64::from(width)),
                    iy.rem_euclid(i64::from(height)),
                )
            } else {
                (
                    ix.clamp(0, i64::from(width) - 1),
                    iy.clamp(0, i64::from(height) - 1),
                )
            };
            let p = pixels[(iy as u32 * width + ix as u32) as usize];
            [
                f64::from((p >> 24) & 0xFF),
                f64::from((p >> 16) & 0xFF),
                f64::from((p >> 8) & 0xFF),
                f64::from(p & 0xFF),
            ]
        };
        let x0 = x.floor();
        let y0 = y.floor();
        let fx = x - x0;
        let fy = y - y0;
        let mut acc = [0.0f64; 4];
        for j in 0..2i64 {
            for i in 0..2i64 {
                let w = (if i == 0 { 1.0 - fx } else { fx }) * (if j == 0 { 1.0 - fy } else { fy });
                if w == 0.0 {
                    continue;
                }
                let s = fetch(x0 as i64 + i, y0 as i64 + j);
                for k in 0..4 {
                    acc[k] += s[k] * w;
                }
            }
        }
        ((acc[0].round() as u32) << 24)
            | ((acc[1].round() as u32) << 16)
            | ((acc[2].round() as u32) << 8)
            | (acc[3].round() as u32)
    }

    /// `applyFilter` with a DisplacementMapFilter from a separate source
    /// bitmap, matching Ruffle's `displacement_map.wgsl`: the map is sampled
    /// at `(x - mapPoint)`, the selected channel displaces by
    /// `(channel - 128) * scale / 256` pixels, and the source is sampled
    /// bilinearly at the displaced position.
    pub fn apply_displacement_from(
        &mut self,
        source: &BitmapData,
        source_rect: &Rect,
        dest_point: &Point,
        p: &DisplacementParams,
    ) {
        let (sx, sy, sw, sh) = source_rect.to_int_rect();
        let dx = to_i32(dest_point.x);
        let dy = to_i32(dest_point.y);
        if sw <= 0 || sh <= 0 {
            return;
        }
        let (mw, mh, map_pixels) = match &p.map {
            Some((w, h, px)) if *w > 0 && *h > 0 => (*w, *h, px),
            // A missing map produces no displacement.
            _ => {
                for yy in 0..sh {
                    for xx in 0..sw {
                        let s = sx + xx;
                        let q = sy + yy;
                        if s < 0 || q < 0 {
                            continue;
                        }
                        if s as u32 >= source.width || q as u32 >= source.height {
                            continue;
                        }
                        let dst_x = dx + xx;
                        let dst_y = dy + yy;
                        if dst_x < 0 || dst_y < 0 {
                            continue;
                        }
                        if dst_x as u32 >= self.width || dst_y as u32 >= self.height {
                            continue;
                        }
                        let px = source.pixels[(q as u32 * source.width + s as u32) as usize];
                        let i = (dst_y as u32 * self.width + dst_x as u32) as usize;
                        self.pixels[i] = premultiply_argb(unpremultiply_argb(px), self.transparent);
                    }
                }
                return;
            }
        };
        for yy in 0..sh {
            for xx in 0..sw {
                let s = sx + xx;
                let q = sy + yy;
                if s < 0 || q < 0 {
                    continue;
                }
                let dst_x = dx + xx;
                let dst_y = dy + yy;
                if dst_x < 0 || dst_y < 0 {
                    continue;
                }
                if dst_x as u32 >= self.width || dst_y as u32 >= self.height {
                    continue;
                }
                if s as u32 >= source.width || q as u32 >= source.height {
                    continue;
                }
                // Map sample position (pixel index space).
                let mx = f64::from(s) - p.map_point.0;
                let my = f64::from(q) - p.map_point.1;
                let (map, map_oob) = if mx < -0.5
                    || my < -0.5
                    || mx > f64::from(mw) - 0.5
                    || my > f64::from(mh) - 0.5
                {
                    // Shader: out-of-map reads are neutral gray (128).
                    (0x8080_8080u32, true)
                } else {
                    (
                        Self::sample_bilinear_argb(map_pixels, mw, mh, mx, my, false),
                        false,
                    )
                };
                let _ = map_oob;
                let gx = f64::from(s) + (Self::displacement_channel(map, p.component_x) - 128.0)
                    * p.scale_x
                    / 256.0;
                let gy = f64::from(q) + (Self::displacement_channel(map, p.component_y) - 128.0)
                    * p.scale_y
                    / 256.0;
                let oob = gx < -0.5
                    || gy < -0.5
                    || gx > f64::from(source.width) - 0.5
                    || gy > f64::from(source.height) - 0.5;
                let out_px = match p.mode.as_str() {
                    "clamp" => {
                        let cx = gx.clamp(0.0, f64::from(source.width) - 1.0);
                        let cy = gy.clamp(0.0, f64::from(source.height) - 1.0);
                        Self::sample_bilinear_argb(
                            &source.pixels,
                            source.width,
                            source.height,
                            cx,
                            cy,
                            false,
                        )
                    }
                    "ignore" if oob => {
                        source.pixels[(q as u32 * source.width + s as u32) as usize]
                    }
                    "color" if oob => {
                        let a = (p.alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
                        ((a) << 24)
                            | ((((p.color >> 16) & 0xFF) * a + 127) / 255 << 16)
                            | ((((p.color >> 8) & 0xFF) * a + 127) / 255 << 8)
                            | (((p.color & 0xFF) * a + 127) / 255)
                    }
                    "wrap" => Self::sample_bilinear_argb(
                        &source.pixels,
                        source.width,
                        source.height,
                        gx,
                        gy,
                        true,
                    ),
                    _ => Self::sample_bilinear_argb(
                        &source.pixels,
                        source.width,
                        source.height,
                        gx,
                        gy,
                        false,
                    ),
                };
                let i = (dst_y as u32 * self.width + dst_x as u32) as usize;
                self.pixels[i] = premultiply_argb(unpremultiply_argb(out_px), self.transparent);
            }
        }
    }

    /// Pointwise `applyFilter` from a separate source bitmap: color matrix
    /// and blur, writing the filtered source region at `dest_point`.
    /// Mirrors the `apply_filter` math but reads from `source`.
    pub fn apply_filter_kind_from(
        &mut self,
        source: &BitmapData,
        source_rect: &Rect,
        dest_point: &Point,
        filter: &Filter,
    ) -> Result<(), BitmapDataError> {
        self.check()?;
        source.check()?;
        let (sx, sy, sw, sh) = source_rect.to_int_rect();
        let dx = to_i32(dest_point.x);
        let dy = to_i32(dest_point.y);
        match filter {
            Filter::ColorMatrix(matrix) => {
                for yy in 0..sh {
                    for xx in 0..sw {
                        let src_x = sx + xx;
                        let src_y = sy + yy;
                        let dst_x = dx + xx;
                        let dst_y = dy + yy;
                        let Some(pixel) = source.raw_get(src_x, src_y) else {
                            continue;
                        };
                        if dst_x < 0 || dst_y < 0 || dst_x as u32 >= self.width || dst_y as u32 >= self.height {
                            continue;
                        }
                        let pixel = unpremultiply_argb(pixel);
                        let [r, g, b, a] = [
                            ((pixel >> 16) & 0xFF) as f32,
                            ((pixel >> 8) & 0xFF) as f32,
                            (pixel & 0xFF) as f32,
                            ((pixel >> 24) & 0xFF) as f32,
                        ];
                        let out = [
                            matrix[0] * r + matrix[1] * g + matrix[2] * b + matrix[3] * a + matrix[4],
                            matrix[5] * r + matrix[6] * g + matrix[7] * b + matrix[8] * a + matrix[9],
                            matrix[10] * r + matrix[11] * g + matrix[12] * b + matrix[13] * a + matrix[14],
                            matrix[15] * r + matrix[16] * g + matrix[17] * b + matrix[18] * a + matrix[19],
                        ];
                        let i = (dst_y as u32 * self.width + dst_x as u32) as usize;
                        let transformed = (clamp_byte(out[3] as f64) << 24)
                            | (clamp_byte(out[0] as f64) << 16)
                            | (clamp_byte(out[1] as f64) << 8)
                            | clamp_byte(out[2] as f64);
                        self.pixels[i] = premultiply_argb(transformed, self.transparent);
                    }
                }
            }
            Filter::Blur { blur_x, blur_y, .. } => {
                let snapshot = source.pixels.clone();
                let radius_x = (blur_x.abs() / 2.0).round() as i32;
                let radius_y = (blur_y.abs() / 2.0).round() as i32;
                for yy in 0..sh {
                    for xx in 0..sw {
                        let src_x = sx + xx;
                        let src_y = sy + yy;
                        let dst_x = dx + xx;
                        let dst_y = dy + yy;
                        if dst_x < 0 || dst_y < 0 || dst_x as u32 >= self.width || dst_y as u32 >= self.height {
                            continue;
                        }
                        let mut sums = [0u64; 4];
                        let mut count = 0u64;
                        for oy in -radius_y..=radius_y {
                            for ox in -radius_x..=radius_x {
                                let nx = src_x + ox;
                                let ny = src_y + oy;
                                if nx < 0 || ny < 0 || nx as u32 >= source.width || ny as u32 >= source.height {
                                    continue;
                                }
                                let pixel = snapshot[(ny as u32 * source.width + nx as u32) as usize];
                                sums[0] += ((pixel >> 24) & 0xFF) as u64;
                                sums[1] += ((pixel >> 16) & 0xFF) as u64;
                                sums[2] += ((pixel >> 8) & 0xFF) as u64;
                                sums[3] += (pixel & 0xFF) as u64;
                                count += 1;
                            }
                        }
                        if count == 0 {
                            continue;
                        }
                        let avg = |s: u64| (s / count) as u32;
                        let transformed = (avg(sums[0]) << 24)
                            | (avg(sums[1]) << 16)
                            | (avg(sums[2]) << 8)
                            | avg(sums[3]);
                        let i = (dst_y as u32 * self.width + dst_x as u32) as usize;
                        self.pixels[i] = premultiply_argb(transformed, self.transparent);
                    }
                }
            }
        }
        Ok(())
    }

    /// Apply a SWF render filter (glow/bevel/gradient/color-matrix/blur
    /// families) from a separate source bitmap through the CPU filter
    /// engine, over the source region padded by the filter's spill
    /// (`filter_engine::filter_padding`), written at `dest_point`.
    ///
    /// Zero-blur GradientGlow/GradientBevel filters produce no effect at
    /// all in Flash (corpus `filters_array_holes`), so they are skipped.
    pub fn apply_engine_filter_from(
        &mut self,
        source: &BitmapData,
        source_rect: &Rect,
        dest_point: &Point,
        filter: &crate::swf::Filter,
    ) {
        use crate::filter_engine::{self, RgbaBuf};
        // Flash applies no *effect* for zero-blur gradient filters, but the
        // filtered source still passes through to the destination (corpus
        // `filters_array_holes` expects the source copied unchanged).
        let impotent_gradient = match filter {
            crate::swf::Filter::GradientGlow(g) | crate::swf::Filter::GradientBevel(g) => {
                g.blur_x.to_f32() <= 1.0 && g.blur_y.to_f32() <= 1.0
            }
            crate::swf::Filter::Blur(b) => b.impotent(),
            crate::swf::Filter::ColorMatrix(c) => c.impotent(),
            _ => false,
        };
        let (sx, sy, sw, sh) = source_rect.to_int_rect();
        if sw <= 0 || sh <= 0 {
            return;
        }
        let (l, t, r, b) = filter_engine::filter_padding(filter);
        let pw = sw as u32 + l + r;
        let ph = sh as u32 + t + b;
        if pw == 0 || ph == 0 {
            return;
        }
        let mut buf = RgbaBuf::premultiplied(pw, ph);
        for yy in 0..sh {
            for xx in 0..sw {
                let s = sx + xx;
                let q = sy + yy;
                if s < 0 || q < 0 || s as u32 >= source.width || q as u32 >= source.height {
                    continue;
                }
                let p = source.pixels[(q as u32 * source.width + s as u32) as usize];
                let o = (((yy as u32 + t) * pw + (xx as u32 + l)) * 4) as usize;
                buf.data[o] = ((p >> 16) & 0xFF) as u8;
                buf.data[o + 1] = ((p >> 8) & 0xFF) as u8;
                buf.data[o + 2] = (p & 0xFF) as u8;
                buf.data[o + 3] = ((p >> 24) & 0xFF) as u8;
            }
        }
        if !impotent_gradient {
            filter_engine::apply_filter(&mut buf, filter);
        }
        let dx = to_i32(dest_point.x) - l as i32;
        let dy = to_i32(dest_point.y) - t as i32;
        for yy in 0..ph as i32 {
            for xx in 0..pw as i32 {
                let dst_x = dx + xx;
                let dst_y = dy + yy;
                if dst_x < 0 || dst_y < 0 {
                    continue;
                }
                if dst_x as u32 >= self.width || dst_y as u32 >= self.height {
                    continue;
                }
                let o = ((yy as u32 * pw + xx as u32) * 4) as usize;
                let pm = ((u32::from(buf.data[o + 3])) << 24)
                    | ((u32::from(buf.data[o])) << 16)
                    | ((u32::from(buf.data[o + 1])) << 8)
                    | u32::from(buf.data[o + 2]);
                let i = (dst_y as u32 * self.width + dst_x as u32) as usize;
                self.pixels[i] = premultiply_argb(unpremultiply_argb(pm), self.transparent);
            }
        }
    }

    /// Apply a convolution filter from a separate source bitmap. The 1x1
    /// identity case uses Ruffle's unsupported-filter non-blend copy path;
    /// other matrices use straight-source convolution with premultiplied
    /// destination storage.
    pub fn apply_filter_from(
        &mut self,
        source: &BitmapData,
        source_rect: &Rect,
        dest_point: &Point,
        filter: &ConvolutionFilterParams,
    ) -> Result<(), BitmapDataError> {
        self.check()?;
        source.check()?;
        if filter.matrix_x <= 0 || filter.matrix_y <= 0 {
            return Ok(());
        }
        let required = (filter.matrix_x as i64)
            .checked_mul(filter.matrix_y as i64)
            .unwrap_or(i64::MAX);
        if required <= 0 || required > 1_000_000 {
            return Err(BitmapDataError::InvalidBitmapData);
        }

        // object_to_rectangle rounds all four edges to even before the
        // applyFilter floor/ceil conversion.
        let x0 = round_to_even(source_rect.x);
        let y0 = round_to_even(source_rect.y);
        let x1 = round_to_even(source_rect.x + source_rect.width);
        let y1 = round_to_even(source_rect.y + source_rect.height);
        let source_point = (x0.floor() as i32, y0.floor() as i32);
        let source_size = ((x1 - x0).ceil() as i32, (y1 - y0).ceil() as i32);
        if source_size.0 <= 0 || source_size.1 <= 0 {
            return Ok(());
        }
        let dest_bounds = PixelRegion::new(0, 0, self.width as i32, self.height as i32);
        let source_bounds = PixelRegion::new(0, 0, source.width as i32, source.height as i32);
        let (dest_region, source_region) = clamp_with_intersection(
            dest_bounds,
            (to_i32(dest_point.x), to_i32(dest_point.y)),
            source_bounds,
            source_point,
            source_size,
        );
        if dest_region.is_empty() || source_region.is_empty() {
            return Ok(());
        }

        let snapshot = if self.same_bitmap(source) {
            Some(self.pixels.clone())
        } else {
            None
        };
        let source_width = source.width;
        let source_height = source.height;
        let source_pixel = |x: i32, y: i32| -> Option<u32> {
            if x < 0 || y < 0 || x as u32 >= source_width || y as u32 >= source_height {
                return None;
            }
            if let Some(pixels) = &snapshot {
                Some(pixels[(y as u32 * source_width + x as u32) as usize])
            } else {
                source.raw_get(x, y)
            }
        };
        let outside_color = || {
            let alpha = clamp_byte(filter.alpha * 255.0);
            (alpha << 24) | (filter.color & 0x00FF_FFFF)
        };
        let identity = filter.matrix_x == 1
            && filter.matrix_y == 1
            && filter.matrix.first() == Some(&1.0)
            && filter.divisor == 1.0
            && filter.bias == 0.0;

        if identity {
            for y in 0..dest_region.height() {
                for x in 0..dest_region.width() {
                    let src_x = source_region.x_min + x as i32;
                    let src_y = source_region.y_min + y as i32;
                    let dst_x = dest_region.x_min + x as i32;
                    let dst_y = dest_region.y_min + y as i32;
                    let Some(src_pixel) = source_pixel(src_x, src_y) else {
                        continue;
                    };
                    let i = (dst_y as u32 * self.width + dst_x as u32) as usize;
                    self.pixels[i] = if self.transparent || !source.transparent {
                        src_pixel
                    } else {
                        let straight = unpremultiply_argb(src_pixel);
                        premultiply_argb(straight | 0xFF00_0000, false)
                    };
                }
            }
            return Ok(());
        }

        // Ruffle does not define a convolution implementation for divisor
        // zero/NaN; using one avoids non-finite output while retaining bias.
        let divisor = if filter.divisor == 0.0 || filter.divisor.is_nan() {
            1.0
        } else {
            filter.divisor
        };
        for y in 0..dest_region.height() {
            for x in 0..dest_region.width() {
                let center_x = source_region.x_min + x as i32;
                let center_y = source_region.y_min + y as i32;
                let center_pixel = source_pixel(center_x, center_y)
                    .map(unpremultiply_argb)
                    .unwrap_or_else(outside_color);
                let mut sums = [0.0f64; 4];
                for my in 0..filter.matrix_y {
                    for mx in 0..filter.matrix_x {
                        let index = (my as i64 * filter.matrix_x as i64 + mx as i64) as usize;
                        let weight = filter.matrix.get(index).copied().unwrap_or(0.0);
                        if weight == 0.0 {
                            continue;
                        }
                        let sample_x = center_x
                            .saturating_add(mx)
                            .saturating_sub(filter.matrix_x / 2);
                        let sample_y = center_y
                            .saturating_add(my)
                            .saturating_sub(filter.matrix_y / 2);
                        let sample = source_pixel(sample_x, sample_y)
                            .map(unpremultiply_argb)
                            .unwrap_or_else(outside_color);
                        sums[0] += ((sample >> 16) & 0xFF) as f64 * weight;
                        sums[1] += ((sample >> 8) & 0xFF) as f64 * weight;
                        sums[2] += (sample & 0xFF) as f64 * weight;
                        sums[3] += ((sample >> 24) & 0xFF) as f64 * weight;
                    }
                }
                let mut channels = [0u32; 4];
                for (channel, sum) in sums.iter().enumerate() {
                    channels[channel] = convolution_channel(
                        *sum / divisor + filter.bias,
                        filter.clamp,
                    );
                }
                if filter.preserve_alpha {
                    channels[3] = (center_pixel >> 24) & 0xFF;
                }
                let straight = (channels[3] << 24)
                    | (channels[0] << 16)
                    | (channels[1] << 8)
                    | channels[2];
                let dst_x = dest_region.x_min + x as i32;
                let dst_y = dest_region.y_min + y as i32;
                let i = (dst_y as u32 * self.width + dst_x as u32) as usize;
                self.pixels[i] = premultiply_argb(straight, self.transparent);
            }
        }
        Ok(())
    }

    /// Apply a filter into the intersection of `source_rect`,
    /// writing at `dest_point`. Colour-matrix filters apply
    /// the matrix; blur filters apply a separable box blur.
    /// `None` is an identity no-op.
    pub fn apply_filter(
        &mut self,
        dest_point: &Point,
        source_rect: &Rect,
        filter: Option<&Filter>,
    ) -> Result<(), BitmapDataError> {
        self.check()?;
        let Some(filter) = filter else {
            return Ok(());
        };
        let (sx, sy, sw, sh) = source_rect.to_int_rect();
        let dx = to_i32(dest_point.x);
        let dy = to_i32(dest_point.y);
        match filter {
            Filter::ColorMatrix(matrix) => {
                for yy in 0..sh {
                    for xx in 0..sw {
                        let src_x = sx + xx;
                        let src_y = sy + yy;
                        let dst_x = dx + xx;
                        let dst_y = dy + yy;
                        let Some(pixel) = self.raw_get(src_x, src_y) else {
                            continue;
                        };
                        if dst_x < 0 || dst_y < 0 || dst_x as u32 >= self.width || dst_y as u32 >= self.height {
                            continue;
                        }
                        let pixel = unpremultiply_argb(pixel);
                        let [r, g, b, a] = [
                            ((pixel >> 16) & 0xFF) as f32,
                            ((pixel >> 8) & 0xFF) as f32,
                            (pixel & 0xFF) as f32,
                            ((pixel >> 24) & 0xFF) as f32,
                        ];
                        let out = [
                            matrix[0] * r + matrix[1] * g + matrix[2] * b + matrix[3] * a + matrix[4],
                            matrix[5] * r + matrix[6] * g + matrix[7] * b + matrix[8] * a + matrix[9],
                            matrix[10] * r + matrix[11] * g + matrix[12] * b + matrix[13] * a + matrix[14],
                            matrix[15] * r + matrix[16] * g + matrix[17] * b + matrix[18] * a + matrix[19],
                        ];
                        let i = (dst_y as u32 * self.width + dst_x as u32) as usize;
                        let transformed = (clamp_byte(out[3] as f64) << 24)
                            | (clamp_byte(out[0] as f64) << 16)
                            | (clamp_byte(out[1] as f64) << 8)
                            | clamp_byte(out[2] as f64);
                        self.pixels[i] = premultiply_argb(transformed, self.transparent);
                    }
                }
            }
            Filter::Blur { blur_x, blur_y, .. } => {
                let snapshot = self.pixels.clone();
                let radius_x = (blur_x.abs() / 2.0).round() as i32;
                let radius_y = (blur_y.abs() / 2.0).round() as i32;
                for yy in 0..sh {
                    for xx in 0..sw {
                        let src_x = sx + xx;
                        let src_y = sy + yy;
                        let dst_x = dx + xx;
                        let dst_y = dy + yy;
                        if dst_x < 0 || dst_y < 0 || dst_x as u32 >= self.width || dst_y as u32 >= self.height {
                            continue;
                        }
                        let mut sums = [0u64; 4];
                        let mut count = 0u64;
                        for oy in -radius_y..=radius_y {
                            for ox in -radius_x..=radius_x {
                                let nx = src_x + ox;
                                let ny = src_y + oy;
                                if nx < 0 || ny < 0 || nx as u32 >= self.width || ny as u32 >= self.height {
                                    continue;
                                }
                                let pixel = snapshot[(ny as u32 * self.width + nx as u32) as usize];
                                sums[0] += ((pixel >> 24) & 0xFF) as u64;
                                sums[1] += ((pixel >> 16) & 0xFF) as u64;
                                sums[2] += ((pixel >> 8) & 0xFF) as u64;
                                sums[3] += (pixel & 0xFF) as u64;
                                count += 1;
                            }
                        }
                        if count > 0 {
                            let i = (dst_y as u32 * self.width + dst_x as u32) as usize;
                            self.pixels[i] = (((sums[0] / count) as u32) << 24)
                                | (((sums[1] / count) as u32) << 16)
                                | (((sums[2] / count) as u32) << 8)
                                | ((sums[3] / count) as u32);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

/// Affine transform used by `draw` (matches `flash.geom.Matrix`
/// layout: `a, b, c, d, tx, ty`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineMatrix {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Default for AffineMatrix {
    fn default() -> AffineMatrix {
        AffineMatrix {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 0.0,
            ty: 0.0,
        }
    }
}

impl AffineMatrix {
    pub fn new(a: f64, b: f64, c: f64, d: f64, tx: f64, ty: f64) -> AffineMatrix {
        AffineMatrix {
            a,
            b,
            c,
            d,
            tx,
            ty,
        }
    }

    pub fn identity() -> AffineMatrix {
        AffineMatrix::default()
    }
}

// ---------------------------------------------------------------------------
// Channel helpers
// ---------------------------------------------------------------------------

fn channel_shift(mask: u32) -> Option<u32> {
    match mask {
        BitmapDataChannel::RED => Some(16),
        BitmapDataChannel::GREEN => Some(8),
        BitmapDataChannel::BLUE => Some(0),
        BitmapDataChannel::ALPHA => Some(24),
        _ => None,
    }
}

fn channel_value(pixel: u32, mask: u32) -> u32 {
    channel_shift(mask).map_or(0, |shift| (pixel >> shift) & 0xFF)
}

fn set_channel(pixel: u32, mask: u32, value: u32) -> u32 {
    match channel_shift(mask) {
        Some(shift) => (pixel & !(0xFF << shift)) | ((value & 0xFF) << shift),
        None => pixel,
    }
}

/// Scale a premultiplied pixel by a normalized 8-bit factor, with the
/// round-to-nearest quantization used by the GPU blend shaders.
fn scale_premul_pixel(pixel: u32, factor: u32) -> u32 {
    let scale = |channel: u32| (channel * factor + 127) / 255;
    (scale((pixel >> 24) & 0xFF) << 24)
        | (scale((pixel >> 16) & 0xFF) << 16)
        | (scale((pixel >> 8) & 0xFF) << 8)
        | scale(pixel & 0xFF)
}

/// Premultiplied source-over, using the exact integer formula verified by
/// Ruffle against Flash Player.
fn blend_over_premul(dest: u32, source: u32) -> u32 {
    let inverse = 256u16 - ((source >> 24) & 0xFF) as u16;
    let channel = |shift: u32| {
        let source_channel = ((source >> shift) & 0xFF) as u16;
        let dest_channel = ((dest >> shift) & 0xFF) as u16;
        (source_channel + ((dest_channel * inverse) >> 8)) as u32
    };
    (channel(24) << 24)
        | (channel(16) << 16)
        | (channel(8) << 8)
        | channel(0)
}

fn unpack_blend_pixel(pixel: u32) -> [f32; 4] {
    [
        ((pixel >> 16) & 0xFF) as f32 / 255.0,
        ((pixel >> 8) & 0xFF) as f32 / 255.0,
        (pixel & 0xFF) as f32 / 255.0,
        ((pixel >> 24) & 0xFF) as f32 / 255.0,
    ]
}

fn pack_blend_pixel(channels: [f32; 4]) -> u32 {
    (clamp_byte((channels[3] * 255.0) as f64) << 24)
        | (clamp_byte((channels[0] * 255.0) as f64) << 16)
        | (clamp_byte((channels[1] * 255.0) as f64) << 8)
        | clamp_byte((channels[2] * 255.0) as f64)
}

fn pack_blend_pixel_difference(channels: [f32; 4]) -> u32 {
    let alpha = (channels[3] * 255.0).trunc().clamp(0.0, 255.0) as u32;
    (alpha << 24)
        | (clamp_byte((channels[0] * 255.0) as f64) << 16)
        | (clamp_byte((channels[1] * 255.0) as f64) << 8)
        | clamp_byte((channels[2] * 255.0) as f64)
}

fn porter_duff_pixel(dest: u32, source: u32, mode: BlendMode) -> u32 {
    let s = unpack_blend_pixel(source);
    let d = unpack_blend_pixel(dest);
    let mut out = [0.0; 4];
    match mode {
        BlendMode::SourceAtop => {
            for channel in 0..4 {
                out[channel] = s[channel] * d[3] + d[channel] * (1.0 - s[3]);
            }
        }
        BlendMode::DestinationAtop => {
            for channel in 0..4 {
                out[channel] = d[channel] * s[3] + s[channel] * (1.0 - d[3]);
            }
        }
        BlendMode::Xor => {
            for channel in 0..4 {
                out[channel] = s[channel] * (1.0 - d[3]) + d[channel] * (1.0 - s[3]);
            }
        }
        BlendMode::DestinationOut => {
            for channel in 0..4 {
                out[channel] = d[channel] * (1.0 - s[3]);
            }
        }
        _ => return dest,
    }
    pack_blend_pixel(out)
}

fn complex_blend_pixel(dest: u32, source: u32, mode: BlendMode) -> u32 {
    let source_alpha = (source >> 24) & 0xFF;
    let dest_alpha = (dest >> 24) & 0xFF;
    if source_alpha == 0 {
        return dest;
    }
    if dest_alpha == 0 {
        return source;
    }
    let s = unpack_blend_pixel(source);
    let d = unpack_blend_pixel(dest);
    let mut out = [0.0; 4];
    out[3] = s[3] + d[3] * (1.0 - s[3]);
    for channel in 0..3 {
        let source_straight = s[channel] / s[3];
        let dest_straight = d[channel] / d[3];
        let blended = match mode {
            BlendMode::Multiply => source_straight * dest_straight,
            BlendMode::Darken => source_straight.min(dest_straight),
            BlendMode::Lighten => source_straight.max(dest_straight),
            BlendMode::Difference => (dest_straight - source_straight).abs(),
            BlendMode::Overlay => {
                if dest_straight <= 0.5 {
                    2.0 * source_straight * dest_straight
                } else {
                    1.0 - 2.0 * (1.0 - dest_straight) * (1.0 - source_straight)
                }
            }
            BlendMode::HardLight => {
                if source_straight <= 0.5 {
                    2.0 * source_straight * dest_straight
                } else {
                    1.0 - 2.0 * (1.0 - dest_straight) * (1.0 - source_straight)
                }
            }
            BlendMode::Invert => 1.0 - dest_straight,
            _ => source_straight,
        };
        out[channel] = s[channel] * (1.0 - d[3])
            + d[channel] * (1.0 - s[3])
            + s[3] * d[3] * blended;
    }
    if mode == BlendMode::Difference {
        pack_blend_pixel_difference(out)
    } else {
        pack_blend_pixel(out)
    }
}

fn gpu_source_over_pixel(dest: u32, source: u32) -> u32 {
    let s = unpack_blend_pixel(source);
    let d = unpack_blend_pixel(dest);
    let mut out = [0.0; 4];
    for channel in 0..4 {
        out[channel] = s[channel] + d[channel] * (1.0 - s[3]);
    }
    pack_blend_pixel(out)
}

fn gpu_over_alpha(dest: u32, source: u32) -> u32 {
    let source_alpha = ((source >> 24) & 0xFF) as f32 / 255.0;
    let dest_alpha = ((dest >> 24) & 0xFF) as f32 / 255.0;
    let alpha = source_alpha + dest_alpha * (1.0 - source_alpha);
    clamp_byte((alpha * 255.0) as f64) << 24
}

fn blend_pixel(dest: u32, source: u32, mode: BlendMode) -> u32 {
    let source_alpha = (source >> 24) & 0xFF;
    match mode {
        BlendMode::Normal
        | BlendMode::Layer
        | BlendMode::Over
        | BlendMode::SourceOver => blend_over_premul(dest, source),
        BlendMode::Screen => gpu_source_over_pixel(dest, source),
        BlendMode::Source => source,
        BlendMode::Destination => dest,
        BlendMode::DestinationOver => gpu_source_over_pixel(source, dest),
        BlendMode::DestinationOut => porter_duff_pixel(dest, source, mode),
        BlendMode::EraseOnTop => scale_premul_pixel(dest, 255 - source_alpha),
        BlendMode::Add => {
            let alpha = gpu_over_alpha(dest, source);
            let add = |shift: u32| {
                (((dest >> shift) & 0xFF) + ((source >> shift) & 0xFF)).min(255)
            };
            alpha | (add(16) << 16) | (add(8) << 8) | add(0)
        }
        BlendMode::Subtract => {
            let alpha = gpu_over_alpha(dest, source);
            let subtract = |shift: u32| {
                ((dest >> shift) & 0xFF).saturating_sub((source >> shift) & 0xFF)
            };
            alpha | (subtract(16) << 16) | (subtract(8) << 8) | subtract(0)
        }
        BlendMode::SourceAtop | BlendMode::DestinationAtop | BlendMode::Xor => {
            porter_duff_pixel(dest, source, mode)
        }
        BlendMode::Multiply
        | BlendMode::Darken
        | BlendMode::Lighten
        | BlendMode::Difference
        | BlendMode::Overlay
        | BlendMode::HardLight
        | BlendMode::Invert => complex_blend_pixel(dest, source, mode),
        BlendMode::MultiplyOnTop => complex_blend_pixel(dest, source, BlendMode::Multiply),
        BlendMode::ScreenOnTop => gpu_source_over_pixel(dest, source),
        BlendMode::AddOnTop => blend_pixel(dest, source, BlendMode::Add),
        BlendMode::SubtractOnTop => blend_pixel(dest, source, BlendMode::Subtract),
        BlendMode::Alpha | BlendMode::Erase => dest,
    }
}

fn draw_blend_pixel(
    dest: u32,
    source: u32,
    mode: BlendMode,
    display_source: bool,
    opaque: bool,
) -> u32 {
    let source_alpha = (source >> 24) & 0xFF;
    let result = match mode {
        BlendMode::Alpha if display_source => {
            if source_alpha == 0 {
                dest
            } else {
                scale_premul_pixel(dest, source_alpha)
            }
        }
        BlendMode::Erase if display_source => {
            if source_alpha == 0 {
                dest
            } else {
                scale_premul_pixel(dest, 255 - source_alpha)
            }
        }
        BlendMode::Alpha | BlendMode::Erase => dest,
        _ => blend_pixel(dest, source, mode),
    };
    if opaque { result | 0xFF00_0000 } else { result }
}

fn threshold_holds(operation: u32, pixel: u32, threshold: u32) -> bool {
    match operation {
        ThresholdOperation::EQUALS => pixel == threshold,
        ThresholdOperation::NOT_EQUALS => pixel != threshold,
        ThresholdOperation::LESS_THAN => pixel < threshold,
        ThresholdOperation::LESS_EQUALS => pixel <= threshold,
        ThresholdOperation::GREATER_THAN => pixel > threshold,
        ThresholdOperation::GREATER_EQUALS => pixel >= threshold,
        _ => false,
    }
}

fn fade_ramp(position: f64, fade_in: f64, fade_out: f64) -> f64 {
    let mut factor = 1.0;
    if fade_in > 0.0 && position < fade_in {
        factor *= position / fade_in;
    }
    if fade_out > 0.0 && position > 1.0 - fade_out {
        factor *= (1.0 - position) / fade_out;
    }
    factor.clamp(0.0, 1.0)
}

fn hash_lattice(x: i32, y: i32, seed: u32) -> f64 {
    let mut h = seed ^ ((x as u32).wrapping_mul(0x9E37_79B9)) ^ ((y as u32).wrapping_mul(0x85EB_CA6B));
    h ^= h >> 16;
    h = h.wrapping_mul(0x21F0_AEDC);
    h ^= h >> 15;
    (h & 0xFFFF) as f64 / 65535.0
}

fn value_noise(x: f64, y: f64, seed: u32) -> f64 {
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - x0 as f64;
    let fy = y - y0 as f64;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let v00 = hash_lattice(x0, y0, seed);
    let v10 = hash_lattice(x0 + 1, y0, seed);
    let v01 = hash_lattice(x0, y0 + 1, seed);
    let v11 = hash_lattice(x0 + 1, y0 + 1, seed);
    let top = v00 + (v10 - v00) * sx;
    let bottom = v01 + (v11 - v01) * sx;
    top + (bottom - top) * sy
}

fn apply_noise_byte(pixel: u32, byte: u32, channel_options: u32) -> u32 {
    let mut result = pixel;
    if channel_options & BitmapDataChannel::RED != 0 {
        result = set_channel(result, BitmapDataChannel::RED, byte);
    }
    if channel_options & BitmapDataChannel::GREEN != 0 {
        result = set_channel(result, BitmapDataChannel::GREEN, byte);
    }
    if channel_options & BitmapDataChannel::BLUE != 0 {
        result = set_channel(result, BitmapDataChannel::BLUE, byte);
    }
    if channel_options & BitmapDataChannel::ALPHA != 0 {
        result = set_channel(result, BitmapDataChannel::ALPHA, byte);
    }
    result
}

// ---------------------------------------------------------------------------
// Bitmap wrapper
// ---------------------------------------------------------------------------

pub struct Bitmap {
    pub bitmap_data: Option<BitmapData>,
    pub x: f64,
    pub y: f64,
    pub pixel_snapping: PixelSnapping,
    pub smoothing: bool,
}

impl Bitmap {
    pub fn new(bitmap_data: Option<BitmapData>) -> Bitmap {
        Bitmap {
            bitmap_data,
            x: 0.0,
            y: 0.0,
            pixel_snapping: PixelSnapping::Auto,
            smoothing: false,
        }
    }

    pub fn width(&self) -> f64 {
        self.bitmap_data
            .as_ref()
            .and_then(|data| data.width().ok())
            .map(|width| width as f64)
            .unwrap_or(0.0)
    }

    pub fn height(&self) -> f64 {
        self.bitmap_data
            .as_ref()
            .and_then(|data| data.height().ok())
            .map(|height| height as f64)
            .unwrap_or(0.0)
    }

    pub fn set_pixel_snapping(&mut self, value: &str) -> Result<(), BitmapDataError> {
        self.pixel_snapping = PixelSnapping::parse(value)?;
        Ok(())
    }
}

