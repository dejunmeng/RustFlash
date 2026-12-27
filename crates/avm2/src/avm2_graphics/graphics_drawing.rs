impl Graphics {
    pub fn new() -> Self {
        Graphics::default()
    }

    /// `clear()` — drops commands, fill and stroke.
    pub fn clear(&mut self) {
        self.commands.clear();
        self.fill = None;
        self.stroke = None;
        self.fill_rule = None;
    }

    /// `copyFrom(source)` — clones the source recorder state.
    pub fn copy_from(&mut self, source: &Graphics) {
        self.commands = source.commands.clone();
        self.fill = source.fill.clone();
        self.stroke = source.stroke.clone();
        self.fill_rule = source.fill_rule;
    }

    /// `readGraphicsData(recurse = true)` — a stub in the reference (always
    /// empty); modelled identically.
    pub fn read_graphics_data(&self) -> Vec<GData> {
        Vec::new()
    }

    // -- fill / stroke state -------------------------------------------------

    /// `beginFill(color:uint, alpha:Number = 1.0)`.  Color `0xFFFFFFFF`
    /// (u32::MAX and only u32::MAX) means "no fill".
    pub fn begin_fill(&mut self, args: &[GArg]) {
        let color = arg_u32(args, 0);
        let alpha = arg_number(args, 1, 1.0);
        if color == u32::MAX {
            self.fill = None;
        } else {
            self.fill = Some(GData::SolidFill(GraphicsSolidFill::new(color, alpha)));
        }
    }

    /// `beginBitmapFill(bitmap, matrix = null, repeat = true,
    /// smooth = false)`.  A null/absent bitmap raises #2007 "bitmap".
    pub fn begin_bitmap_fill(&mut self, args: &[GArg]) -> Result<(), GraphicsError> {
        let bitmap = match args.first() {
            Some(GArg::Bitmap(b)) => *b,
            _ => None,
        };
        let bitmap = bitmap.ok_or(GraphicsError::NullParameter2007 { name: "bitmap" })?;
        let matrix = match arg_optional(args, 1) {
            Some(GArg::Matrix(m)) => *m,
            _ => None,
        };
        let repeat = arg_bool(args, 2, true);
        let smooth = arg_bool(args, 3, false);
        self.fill = Some(GData::BitmapFill(GraphicsBitmapFill::new(
            Some(bitmap),
            matrix,
            repeat,
            smooth,
        )));
        Ok(())
    }

    /// `beginGradientFill(type, colors, alphas, ratios, matrix,
    /// spreadMethod = "pad", interpolationMethod = "rgb", focalPointRatio = 0)`
    /// — the fill variant.
    pub fn begin_gradient_fill(&mut self, args: &[GArg]) -> Result<(), GraphicsError> {
        let fill = self.parse_gradient_args(args)?;
        self.fill = Some(GData::GradientFill(fill));
        Ok(())
    }

    /// `lineGradientStyle(...)` — same parsing/validation, but sets the
    /// *stroke's* fill; a no-op when no stroke is active (mirroring
    /// `Drawing::set_line_fill_style`).
    pub fn line_gradient_style(&mut self, args: &[GArg]) -> Result<(), GraphicsError> {
        let fill = self.parse_gradient_args(args)?;
        if let Some(stroke) = &mut self.stroke {
            stroke.fill = Some(GData::GradientFill(fill));
        }
        Ok(())
    }

    /// Shared `beginGradientFill`/`lineGradientStyle` argument parsing.
    fn parse_gradient_args(&self, args: &[GArg]) -> Result<GraphicsGradientFill, GraphicsError> {
        // type: strict "linear"/"radial", else #2008 "type".
        let type_str = arg_string(args, 0);
        let gradient_type =
            GradientType::parse(&type_str).ok_or(GraphicsError::ParameterInvalid2008 {
                name: "type",
            })?;
        // colors: required sequence, else #2007 "colors".
        let colors_arg = arg_optional(args, 1).ok_or(GraphicsError::NullParameter2007 {
            name: "colors",
        })?;
        let colors: Vec<u32> = match colors_arg {
            GArg::Seq(items) => items.iter().map(|a| a.to_u32()).collect(),
            other => vec![other.to_u32()],
        };
        let alphas: Option<Vec<f64>> = match arg_optional(args, 2) {
            Some(GArg::Seq(items)) => Some(items.iter().map(|a| a.to_number()).collect()),
            _ => None,
        };
        let ratios: Option<Vec<f64>> = match arg_optional(args, 3) {
            Some(GArg::Seq(items)) => Some(items.iter().map(|a| a.to_number()).collect()),
            _ => None,
        };
        let matrix = match arg_optional(args, 4) {
            Some(GArg::Matrix(m)) => *m,
            _ => None,
        };
        // spread/interpolation are lenient.
        let spread_method = arg_string(args, 5);
        let interpolation_method = arg_string(args, 6);
        let focal_point_ratio = arg_number(args, 7, 0.0);
        // Validate the resolved records like the reference does at draw time.
        let probe = GraphicsGradientFill::new(
            gradient_type.as_str(),
            colors.clone(),
            alphas.clone(),
            ratios.clone(),
            matrix,
            spread_method.clone(),
            interpolation_method.clone(),
            focal_point_ratio,
        );
        let _ = probe.build_records()?;
        Ok(probe)
    }

    /// `endFill()` — removes the fill.
    pub fn end_fill(&mut self) {
        self.fill = None;
    }

    /// `lineStyle(thickness = NaN, color = 0, alpha = 1.0,
    /// pixelHinting = false, scaleMode = "normal", caps = null, joints = null,
    /// miterLimit = 3)`.  A NaN thickness (the default) clears the stroke.
    pub fn line_style(&mut self, args: &[GArg]) {
        let thickness = arg_number(args, 0, f64::NAN);
        if thickness.is_nan() {
            self.stroke = None;
            return;
        }
        let color = arg_u32(args, 1);
        let alpha = arg_number(args, 2, 1.0);
        let pixel_hinting = arg_bool(args, 3, false);
        let scale_mode = LineScaleMode::parse_lenient(&arg_string(args, 4));
        let caps_arg = arg_optional(args, 5).map(|a| a.to_string());
        let caps = CapsStyle::parse_lenient(caps_arg.as_deref());
        let joints_arg = arg_optional(args, 6).map(|a| a.to_string());
        let joints = JointStyle::parse_lenient(joints_arg.as_deref());
        let miter_limit = arg_number(args, 7, 3.0);
        self.stroke = Some(StrokeState {
            thickness: thickness.clamp(0.0, 255.0),
            color,
            alpha,
            pixel_hinting,
            scale_mode,
            caps,
            joints,
            miter_limit,
            fill: None,
        });
    }

    /// `lineBitmapStyle(bitmap, matrix = null, repeat = true, smooth =
    /// false)` — sets the stroke's fill; no-op without an active stroke.
    pub fn line_bitmap_style(&mut self, args: &[GArg]) -> Result<(), GraphicsError> {
        let bitmap = match args.first() {
            Some(GArg::Bitmap(b)) => *b,
            _ => None,
        };
        let bitmap = bitmap.ok_or(GraphicsError::NullParameter2007 { name: "bitmap" })?;
        let matrix = match arg_optional(args, 1) {
            Some(GArg::Matrix(m)) => *m,
            _ => None,
        };
        let repeat = arg_bool(args, 2, true);
        let smooth = arg_bool(args, 3, false);
        if let Some(stroke) = &mut self.stroke {
            stroke.fill = Some(GData::BitmapFill(GraphicsBitmapFill::new(
                Some(bitmap),
                matrix,
                repeat,
                smooth,
            )));
        }
        Ok(())
    }

    // -- direct path commands --------------------------------------------------

    /// `moveTo(x, y)`.
    pub fn move_to(&mut self, args: &[GArg]) {
        let x = arg_number(args, 0, 0.0);
        let y = arg_number(args, 1, 0.0);
        self.commands.push(DrawCommand::MoveTo { x, y });
    }

    /// `lineTo(x, y)`.
    pub fn line_to(&mut self, args: &[GArg]) {
        let x = arg_number(args, 0, 0.0);
        let y = arg_number(args, 1, 0.0);
        self.commands.push(DrawCommand::LineTo { x, y });
    }

    /// `curveTo(controlX, controlY, anchorX, anchorY)`.
    pub fn curve_to(&mut self, args: &[GArg]) {
        let control_x = arg_number(args, 0, 0.0);
        let control_y = arg_number(args, 1, 0.0);
        let anchor_x = arg_number(args, 2, 0.0);
        let anchor_y = arg_number(args, 3, 0.0);
        self.commands.push(DrawCommand::QuadraticCurveTo {
            control_x,
            control_y,
            anchor_x,
            anchor_y,
        });
    }

    /// `cubicCurveTo(controlX1, controlY1, controlX2, controlY2, anchorX,
    /// anchorY)`.
    pub fn cubic_curve_to(&mut self, args: &[GArg]) {
        let control_a_x = arg_number(args, 0, 0.0);
        let control_a_y = arg_number(args, 1, 0.0);
        let control_b_x = arg_number(args, 2, 0.0);
        let control_b_y = arg_number(args, 3, 0.0);
        let anchor_x = arg_number(args, 4, 0.0);
        let anchor_y = arg_number(args, 5, 0.0);
        self.commands.push(DrawCommand::CubicCurveTo {
            control_a_x,
            control_a_y,
            control_b_x,
            control_b_y,
            anchor_x,
            anchor_y,
        });
    }

    // -- shape helpers ---------------------------------------------------------

    fn push_q(&mut self, control: (f64, f64), anchor: (f64, f64)) {
        self.commands.push(DrawCommand::QuadraticCurveTo {
            control_x: control.0,
            control_y: control.1,
            anchor_x: anchor.0,
            anchor_y: anchor.1,
        });
    }

    /// Transcription of the reference `draw_round_rect_internal`: corner
    /// radii are clamped to half the rect size, and the path starts at the
    /// bottom-right corner (Flash's order: BR -> BL -> TL -> TR), emitting 1
    /// MoveTo, 8 QuadraticCurveTo and 4 LineTo commands.
    fn draw_round_rect_internal(
        &mut self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        tl_w: f64,
        tl_h: f64,
        tr_w: f64,
        tr_h: f64,
        bl_w: f64,
        bl_h: f64,
        br_w: f64,
        br_h: f64,
    ) {
        let ucp = UNIT_CIRCLE_POINTS;
        let hw = width / 2.0;
        let hh = height / 2.0;
        let tl_w = tl_w.min(hw);
        let tl_h = tl_h.min(hh);
        let tr_w = tr_w.min(hw);
        let tr_h = tr_h.min(hh);
        let bl_w = bl_w.min(hw);
        let bl_h = bl_h.min(hh);
        let br_w = br_w.min(hw);
        let br_h = br_h.min(hh);

        // Corner centers and sign patterns: (sign_x, sign_y).
        let br = (x + width - br_w, y + height - br_h, 1.0f64, 1.0f64);
        let bl = (x + bl_w, y + height - bl_h, -1.0, 1.0);
        let tl = (x + tl_w, y + tl_h, -1.0, -1.0);
        let tr = (x + width - tr_w, y + tr_h, 1.0, -1.0);

        // point(corner, ucp index) with the corner's signs and radii.
        let p = |(cx, cy, sx, sy): (f64, f64, f64, f64), i: usize, w: f64, h: f64| {
            (cx + sx * w * ucp[i].0, cy + sy * h * ucp[i].1)
        };

        let (br_cx, br_cy, br_sx, br_sy) = br;
        let (bl_cx, bl_cy, bl_sx, bl_sy) = bl;
        let (tl_cx, tl_cy, tl_sx, tl_sy) = tl;
        let (tr_cx, tr_cy, tr_sx, tr_sy) = tr;

        let br_start = p((br_cx, br_cy, br_sx, br_sy), 2, br_w, br_h);
        self.commands.push(DrawCommand::MoveTo {
            x: br_start.0,
            y: br_start.1,
        });

        // Bottom-right ellipse (first half).
        self.push_q(
            p((br_cx, br_cy, br_sx, br_sy), 3, br_w, br_h),
            p((br_cx, br_cy, br_sx, br_sy), 4, br_w, br_h),
        );

        // Bottom line.
        let left_b = p((bl_cx, bl_cy, bl_sx, bl_sy), 4, bl_w, bl_h);
        self.commands.push(DrawCommand::LineTo {
            x: left_b.0,
            y: left_b.1,
        });

        // Bottom-left ellipse.
        self.push_q(
            p((bl_cx, bl_cy, bl_sx, bl_sy), 3, bl_w, bl_h),
            p((bl_cx, bl_cy, bl_sx, bl_sy), 2, bl_w, bl_h),
        );
        self.push_q(
            p((bl_cx, bl_cy, bl_sx, bl_sy), 1, bl_w, bl_h),
            p((bl_cx, bl_cy, bl_sx, bl_sy), 0, bl_w, bl_h),
        );

        // Left side.
        let top_l = p((tl_cx, tl_cy, tl_sx, tl_sy), 0, tl_w, tl_h);
        self.commands.push(DrawCommand::LineTo {
            x: top_l.0,
            y: top_l.1,
        });

        // Top-left ellipse.
        self.push_q(
            p((tl_cx, tl_cy, tl_sx, tl_sy), 1, tl_w, tl_h),
            p((tl_cx, tl_cy, tl_sx, tl_sy), 2, tl_w, tl_h),
        );
        self.push_q(
            p((tl_cx, tl_cy, tl_sx, tl_sy), 3, tl_w, tl_h),
            p((tl_cx, tl_cy, tl_sx, tl_sy), 4, tl_w, tl_h),
        );

        // Top side.
        let right_t = p((tr_cx, tr_cy, tr_sx, tr_sy), 4, tr_w, tr_h);
        self.commands.push(DrawCommand::LineTo {
            x: right_t.0,
            y: right_t.1,
        });

        // Top-right ellipse.
        self.push_q(
            p((tr_cx, tr_cy, tr_sx, tr_sy), 3, tr_w, tr_h),
            p((tr_cx, tr_cy, tr_sx, tr_sy), 2, tr_w, tr_h),
        );
        self.push_q(
            p((tr_cx, tr_cy, tr_sx, tr_sy), 1, tr_w, tr_h),
            p((tr_cx, tr_cy, tr_sx, tr_sy), 0, tr_w, tr_h),
        );

        // Right side & other half of the bottom-right ellipse.
        let bottom_r = p((br_cx, br_cy, br_sx, br_sy), 0, br_w, br_h);
        self.commands.push(DrawCommand::LineTo {
            x: bottom_r.0,
            y: bottom_r.1,
        });
        self.push_q(
            p((br_cx, br_cy, br_sx, br_sy), 1, br_w, br_h),
            br_start,
        );
    }

    /// `drawRect(x, y, width, height)` — MoveTo + 4 LineTo (back to start).
    pub fn draw_rect(&mut self, args: &[GArg]) {
        let x = arg_number(args, 0, 0.0);
        let y = arg_number(args, 1, 0.0);
        let width = arg_number(args, 2, 0.0);
        let height = arg_number(args, 3, 0.0);
        self.commands.push(DrawCommand::MoveTo { x, y });
        self.commands.push(DrawCommand::LineTo {
            x: x + width,
            y,
        });
        self.commands.push(DrawCommand::LineTo {
            x: x + width,
            y: y + height,
        });
        self.commands.push(DrawCommand::LineTo {
            x,
            y: y + height,
        });
        self.commands.push(DrawCommand::LineTo { x, y });
    }

    /// `drawRoundRect(x, y, width, height, ellipseWidth, ellipseHeight =
    /// NaN)` — a NaN ellipse height falls back to the ellipse width; radii
    /// are halved before being clamped by the internal helper.
    pub fn draw_round_rect(&mut self, args: &[GArg]) {
        let x = arg_number(args, 0, 0.0);
        let y = arg_number(args, 1, 0.0);
        let width = arg_number(args, 2, 0.0);
        let height = arg_number(args, 3, 0.0);
        let ellipse_width = arg_number(args, 4, 0.0);
        let mut ellipse_height = arg_number(args, 5, f64::NAN);
        if ellipse_height.is_nan() {
            ellipse_height = ellipse_width;
        }
        let ew = ellipse_width / 2.0;
        let eh = ellipse_height / 2.0;
        self.draw_round_rect_internal(
            x, y, width, height, ew, eh, ew, eh, ew, eh, ew, eh,
        );
    }

    /// `drawRoundRectComplex(x, y, width, height, topLeftRadius,
    /// topRightRadius, bottomLeftRadius, bottomRightRadius)` — circular
    /// corners (radius used for both axes).
    pub fn draw_round_rect_complex(&mut self, args: &[GArg]) {
        let x = arg_number(args, 0, 0.0);
        let y = arg_number(args, 1, 0.0);
        let width = arg_number(args, 2, 0.0);
        let height = arg_number(args, 3, 0.0);
        let tl = arg_number(args, 4, 0.0);
        let tr = arg_number(args, 5, 0.0);
        let bl = arg_number(args, 6, 0.0);
        let br = arg_number(args, 7, 0.0);
        self.draw_round_rect_internal(x, y, width, height, tl, tl, tr, tr, bl, bl, br, br);
    }

    /// `drawCircle(x, y, radius)` — a round rect with fully round corners.
    pub fn draw_circle(&mut self, args: &[GArg]) {
        let x = arg_number(args, 0, 0.0);
        let y = arg_number(args, 1, 0.0);
        let radius = arg_number(args, 2, 0.0);
        self.draw_round_rect_internal(
            x - radius,
            y - radius,
            radius * 2.0,
            radius * 2.0,
            radius,
            radius,
            radius,
            radius,
            radius,
            radius,
            radius,
            radius,
        );
    }

    /// `drawEllipse(x, y, width, height)`.
    pub fn draw_ellipse(&mut self, args: &[GArg]) {
        let x = arg_number(args, 0, 0.0);
        let y = arg_number(args, 1, 0.0);
        let width = arg_number(args, 2, 0.0);
        let height = arg_number(args, 3, 0.0);
        let hw = width / 2.0;
        let hh = height / 2.0;
        self.draw_round_rect_internal(
            x, y, width, height, hw, hh, hw, hh, hw, hh, hw, hh,
        );
    }

    // -- drawPath ---------------------------------------------------------------

    /// `drawPath(commands:Vector.<int>, data:Vector.<Number>,
    /// winding:String = "evenOdd")`.
    ///
    /// Reference behaviour (corpus `graphics_draw_path`):
    /// * empty commands short-circuit without error, even with odd data;
    /// * an odd *total* data length raises #2004 (checked before any
    ///   consumption, so superfluous trailing values still fail);
    /// * an unknown command id silently stops processing;
    /// * running out of data mid-command silently stops;
    /// * an invalid winding string raises #2008 "winding".
    pub fn draw_path(&mut self, args: &[GArg]) -> Result<(), GraphicsError> {
        let commands: Vec<i32> = match arg_optional(args, 0) {
            Some(a) => a.as_i32_seq().unwrap_or_default(),
            None => Vec::new(),
        };
        let data: Vec<f64> = match arg_optional(args, 1) {
            Some(a) => a.as_number_seq().unwrap_or_default(),
            None => Vec::new(),
        };
        let winding_str = match args.get(2) {
            Some(a) => a.to_string(),
            None => "evenOdd".to_string(), // AS3 signature default
        };
        let winding = PathWinding::parse(&winding_str).ok_or(
            GraphicsError::ParameterInvalid2008 { name: "winding" },
        )?;
        self.process_commands(&commands, &data, winding)
    }

    /// Shared `process_commands`: records the command stream, tracking the
    /// active fill rule like the reference (set, then reset).
    fn process_commands(
        &mut self,
        commands: &[i32],
        data: &[f64],
        winding: PathWinding,
    ) -> Result<(), GraphicsError> {
        // Flash special-cases empty commands (no error even with odd data).
        if commands.is_empty() {
            return Ok(());
        }
        // The parity error is thrown regardless of superfluous data.
        if data.len() % 2 != 0 {
            return Err(GraphicsError::ArgumentError2004);
        }
        self.fill_rule = Some(winding);

        let mut di = 0usize;
        let read_point = |di: &mut usize| -> Option<(f64, f64)> {
            let x = *data.get(*di)?;
            let y = *data.get(*di + 1)?;
            *di += 2;
            Some((x, y))
        };

        for &command in commands {
            let stop = match command {
                graphics_path_command::NO_OP => false,
                graphics_path_command::MOVE_TO => {
                    match read_point(&mut di) {
                        Some((x, y)) => {
                            self.commands.push(DrawCommand::MoveTo { x, y });
                            false
                        }
                        None => true,
                    }
                }
                graphics_path_command::LINE_TO => {
                    match read_point(&mut di) {
                        Some((x, y)) => {
                            self.commands.push(DrawCommand::LineTo { x, y });
                            false
                        }
                        None => true,
                    }
                }
                graphics_path_command::CURVE_TO => {
                    let control = read_point(&mut di);
                    let anchor = control.and_then(|_| read_point(&mut di));
                    match (control, anchor) {
                        (Some(c), Some(a)) => {
                            self.commands.push(DrawCommand::QuadraticCurveTo {
                                control_x: c.0,
                                control_y: c.1,
                                anchor_x: a.0,
                                anchor_y: a.1,
                            });
                            false
                        }
                        _ => true,
                    }
                }
                graphics_path_command::WIDE_MOVE_TO => {
                    // Skip the two ignored padding values.
                    di = di.saturating_add(2);
                    match read_point(&mut di) {
                        Some((x, y)) => {
                            self.commands.push(DrawCommand::MoveTo { x, y });
                            false
                        }
                        None => true,
                    }
                }
                graphics_path_command::WIDE_LINE_TO => {
                    di = di.saturating_add(2);
                    match read_point(&mut di) {
                        Some((x, y)) => {
                            self.commands.push(DrawCommand::LineTo { x, y });
                            false
                        }
                        None => true,
                    }
                }
                graphics_path_command::CUBIC_CURVE_TO => {
                    let ca = read_point(&mut di);
                    let rest = ca.and_then(|_| {
                        let cb = read_point(&mut di);
                        cb.and_then(|cb| read_point(&mut di).map(|a| (cb, a)))
                    });
                    match (ca, rest) {
                        (Some(a), Some((b, anchor))) => {
                            self.commands.push(DrawCommand::CubicCurveTo {
                                control_a_x: a.0,
                                control_a_y: a.1,
                                control_b_x: b.0,
                                control_b_y: b.1,
                                anchor_x: anchor.0,
                                anchor_y: anchor.1,
                            });
                            false
                        }
                        _ => true,
                    }
                }
                // Unknown commands stop processing.
                _ => true,
            };
            if stop {
                break;
            }
        }

        // Reset the fill rule after drawing.
        self.fill_rule = None;
        Ok(())
    }

    // -- drawTriangles ----------------------------------------------------------

    /// `drawTriangles(vertices, indices = null, uvtData = null,
    /// culling = "none")`.
    ///
    /// Validation matrix (corpus `graphics_draw_triangles`), all failures
    /// raising #2004:
    /// * vertices must have an even length (1/3/5... fail; 0 short-circuits);
    /// * with indices: indices must be a multiple of 3 (0 short-circuits),
    ///   and Flash stops at the first out-of-bounds index triple;
    /// * without indices: vertices must additionally be a multiple of 3
    ///   point-triples (2/4 values fail);
    /// * culling must be exactly "none"/"positive"/"negative" (null fails).
    ///
    /// Each surviving triangle records MoveTo(a), LineTo(b), LineTo(c),
    /// LineTo(a).  `uvtData` is accepted and ignored (Ruffle stubs it).
    pub fn draw_triangles(
        &mut self,
        args: &[GArg],
    ) -> Result<(), GraphicsError> {
        let vertices: Vec<f64> = match arg_optional(args, 0) {
            Some(a) => a.as_number_seq().unwrap_or_default(),
            None => Vec::new(),
        };
        let indices: Option<Vec<i32>> = match arg_optional(args, 1) {
            Some(a) => a.as_i32_seq(),
            None => None,
        };
        let culling = match args.get(3) {
            None => TriangleCulling::None, // AS3 signature default
            Some(a) => TriangleCulling::parse(&a.to_string())
                .ok_or(GraphicsError::ArgumentError2004)?,
        };
        let triangles = triangle_data(&vertices, indices.as_deref())?;
        for tri in triangles {
            let orientation = triangle_orientation(&tri);
            if culling.culls(orientation) {
                continue;
            }
            self.commands.push(DrawCommand::MoveTo { x: tri[0].0, y: tri[0].1 });
            self.commands.push(DrawCommand::LineTo { x: tri[1].0, y: tri[1].1 });
            self.commands.push(DrawCommand::LineTo { x: tri[2].0, y: tri[2].1 });
            self.commands.push(DrawCommand::LineTo { x: tri[0].0, y: tri[0].1 });
        }
        Ok(())
    }

    // -- drawGraphicsData ---------------------------------------------------------

    /// `drawGraphicsData(graphicsData:Vector.<IGraphicsData>)` — dispatches
    /// each element like the reference `handle_igraphics_data`.
    pub fn draw_graphics_data(&mut self, args: &[GArg]) -> Result<(), GraphicsError> {
        let items: Vec<GData> = match args.first() {
            Some(GArg::Seq(items)) => items
                .iter()
                .filter_map(|a| match a {
                    GArg::Data(d) => Some(d.clone()),
                    _ => None, // non-object elements are skipped
                })
                .collect(),
            _ => return Ok(()),
        };
        for item in items {
            self.handle_graphics_data(&item)?;
        }
        Ok(())
    }

    fn handle_graphics_data(&mut self, data: &GData) -> Result<(), GraphicsError> {
        match data {
            GData::SolidFill(fill) => {
                // Top-level solid fills treat u32::MAX as no fill.
                if fill.color == u32::MAX {
                    self.fill = None;
                } else {
                    self.fill = Some(GData::SolidFill(fill.clone()));
                }
            }
            GData::EndFill(_) => self.fill = None,
            GData::GradientFill(fill) => {
                // Validate the gradient type at draw time (the reference
                // re-parses the stored raw string here).
                fill.build_records()?;
                self.fill = Some(GData::GradientFill(fill.clone()));
            }
            GData::BitmapFill(fill) => {
                if fill.bitmap_data.is_none() {
                    return Err(GraphicsError::NullParameter2007 { name: "bitmap" });
                }
                self.fill = Some(GData::BitmapFill(fill.clone()));
            }
            GData::Stroke(stroke) => {
                if stroke.thickness.is_nan() {
                    self.stroke = None;
                } else {
                    let mut state = match stroke.resolve()? {
                        Some(s) => s,
                        None => return Ok(()), // unreachable: NaN checked above
                    };
                    // Stroke-internal fills resolve like
                    // `handle_stroke_igraphics_fill`: solid fills do NOT get
                    // the u32::MAX special handling; gradients validate at
                    // draw time; a null bitmap raises #2007.
                    if let Some(fill) = &stroke.fill {
                        state.fill = match fill.as_ref() {
                            GData::SolidFill(_) => Some((**fill).clone()),
                            GData::GradientFill(g) => {
                                g.build_records()?;
                                Some((**fill).clone())
                            }
                            GData::BitmapFill(b) => {
                                if b.bitmap_data.is_none() {
                                    return Err(GraphicsError::NullParameter2007 {
                                        name: "bitmap",
                                    });
                                }
                                Some((**fill).clone())
                            }
                            GData::EndFill(_) => None,
                            // Paths and unknown kinds inside a stroke fill
                            // are ignored (the reference warns + uses None).
                            _ => None,
                        };
                    }
                    self.stroke = Some(state);
                }
            }
            GData::Path(path) => {
                let winding = PathWinding::parse(&path.winding).ok_or(
                    GraphicsError::ParameterInvalid2008 { name: "winding" },
                )?;
                let commands = path.commands.clone().unwrap_or_default();
                let data = path.data.clone().unwrap_or_default();
                self.process_commands(&commands, &data, winding)?;
            }
            GData::TrianglePath(tri) => {
                let culling = TriangleCulling::parse(&tri.culling)
                    .ok_or(GraphicsError::ParameterInvalid2008 {
                        name: "culling",
                    })?;
                if let Some(vertices) = &tri.vertices {
                    let triangles =
                        triangle_data(vertices, tri.indices.as_deref())?;
                    for t in triangles {
                        let orientation = triangle_orientation(&t);
                        if culling.culls(orientation) {
                            continue;
                        }
                        self.commands.push(DrawCommand::MoveTo { x: t[0].0, y: t[0].1 });
                        self.commands.push(DrawCommand::LineTo { x: t[1].0, y: t[1].1 });
                        self.commands.push(DrawCommand::LineTo { x: t[2].0, y: t[2].1 });
                        self.commands.push(DrawCommand::LineTo { x: t[0].0, y: t[0].1 });
                    }
                }
            }
        }
        Ok(())
    }

    // -- geometry helpers -----------------------------------------------------------

    /// Bounding box over all recorded commands.  Curves contribute their
    /// control points, so the result is the control hull — a superset of the
    /// true curve bounds (use [`Graphics::flatten_bounds`] for a tighter box).
    /// `None` when there is no finite geometry.
    pub fn bounds(&self) -> Option<Bounds> {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut any = false;
        for cmd in &self.commands {
            for (x, y) in cmd.points() {
                if x.is_nan() || y.is_nan() {
                    continue;
                }
                any = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
        if any {
            Some(Bounds {
                min_x,
                min_y,
                max_x,
                max_y,
            })
        } else {
            None
        }
    }

    /// Flatten curves into polylines (one per MoveTo-delimited subpath).
    /// `segments` controls the subdivision density per curve.
    pub fn flatten(&self, segments: usize) -> Vec<Vec<(f64, f64)>> {
        let segments = segments.max(1);
        let mut out: Vec<Vec<(f64, f64)>> = Vec::new();
        let mut current: Vec<(f64, f64)> = Vec::new();
        let mut cursor: Option<(f64, f64)> = None;
        for cmd in &self.commands {
            match *cmd {
                DrawCommand::MoveTo { x, y } => {
                    if !current.is_empty() {
                        out.push(std::mem::take(&mut current));
                    }
                    current.push((x, y));
                    cursor = Some((x, y));
                }
                DrawCommand::LineTo { x, y } => {
                    current.push((x, y));
                    cursor = Some((x, y));
                }
                DrawCommand::QuadraticCurveTo {
                    control_x,
                    control_y,
                    anchor_x,
                    anchor_y,
                } => {
                    if let Some((sx, sy)) = cursor {
                        for i in 1..=segments {
                            let t = i as f64 / segments as f64;
                            let mt = 1.0 - t;
                            let x = mt * mt * sx + 2.0 * mt * t * control_x + t * t * anchor_x;
                            let y = mt * mt * sy + 2.0 * mt * t * control_y + t * t * anchor_y;
                            current.push((x, y));
                        }
                    }
                    cursor = Some((anchor_x, anchor_y));
                }
                DrawCommand::CubicCurveTo {
                    control_a_x,
                    control_a_y,
                    control_b_x,
                    control_b_y,
                    anchor_x,
                    anchor_y,
                } => {
                    if let Some((sx, sy)) = cursor {
                        for i in 1..=segments {
                            let t = i as f64 / segments as f64;
                            let mt = 1.0 - t;
                            let b0 = mt * mt * mt;
                            let b1 = 3.0 * mt * mt * t;
                            let b2 = 3.0 * mt * t * t;
                            let b3 = t * t * t;
                            let x = b0 * sx + b1 * control_a_x + b2 * control_b_x + b3 * anchor_x;
                            let y = b0 * sy + b1 * control_a_y + b2 * control_b_y + b3 * anchor_y;
                            current.push((x, y));
                        }
                    }
                    cursor = Some((anchor_x, anchor_y));
                }
            }
        }
        if !current.is_empty() {
            out.push(current);
        }
        out
    }

    /// Bounding box of the flattened geometry (tighter than [`bounds`] for
    /// curves; still approximate — it depends on `segments`).
    pub fn flatten_bounds(&self, segments: usize) -> Option<Bounds> {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut any = false;
        for line in self.flatten(segments) {
            for (x, y) in line {
                if x.is_nan() || y.is_nan() {
                    continue;
                }
                any = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
        if any {
            Some(Bounds {
                min_x,
                min_y,
                max_x,
                max_y,
            })
        } else {
            None
        }
    }
}

/// Signed triangle orientation: `(bx-ax)*(cy-ay) - (by-ay)*(cx-ax)`.
fn triangle_orientation(tri: &[(f64, f64); 3]) -> f64 {
    let (ax, ay) = tri[0];
    let (bx, by) = tri[1];
    let (cx, cy) = tri[2];
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

/// Validate + expand `drawTriangles` geometry, mirroring `TriangleData::new`:
/// * vertices must be whole point pairs (else #2004); empty => no triangles;
/// * with indices: indices must be whole triples (else #2004); empty => none;
///   out-of-bounds indices stop processing at the first bad triple
///   (`take_while` semantics — negative indices count as out of bounds);
/// * without indices: points must be whole triples (else #2004).
fn triangle_data(
    vertices: &[f64],
    indices: Option<&[i32]>,
) -> Result<Vec<[(f64, f64); 3]>, GraphicsError> {
    if vertices.len() % 2 != 0 {
        return Err(GraphicsError::ArgumentError2004);
    }
    let pairs: Vec<(f64, f64)> = vertices
        .chunks_exact(2)
        .map(|c| (c[0], c[1]))
        .collect();
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(indices) = indices {
        if indices.len() % 3 != 0 {
            return Err(GraphicsError::ArgumentError2004);
        }
        if indices.is_empty() {
            return Ok(Vec::new());
        }
        let num_vertices = pairs.len();
        let mut out = Vec::new();
        for triple in indices.chunks_exact(3) {
            let ok = triple.iter().all(|&i| {
                let idx = (i as u32) as usize;
                idx < num_vertices
            });
            if !ok {
                // Flash stops at the first out-of-bounds index.
                break;
            }
            out.push([
                pairs[triple[0] as usize],
                pairs[triple[1] as usize],
                pairs[triple[2] as usize],
            ]);
        }
        Ok(out)
    } else {
        if pairs.len() % 3 != 0 {
            return Err(GraphicsError::ArgumentError2004);
        }
        let mut out = Vec::new();
        for chunk in pairs.chunks_exact(3) {
            out.push([chunk[0], chunk[1], chunk[2]]);
        }
        Ok(out)
    }
}// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

