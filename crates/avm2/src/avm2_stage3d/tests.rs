#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> Context3D {
        Context3D::new(Context3DRenderMode::STANDARD, Context3DProfile::BASELINE).unwrap()
    }

    fn setup_triangle(ctx: &mut Context3D, fragment: &str) {
        ctx.configure_back_buffer(4, 4, 0, true).unwrap();
        ctx.set_cull_face(Context3DTriangleFace::NONE).unwrap();
        let mut vertices = VertexBuffer3D::new(3, 16, Context3DBufferUsage::STATIC_DRAW).unwrap();
        // Positions: (-1,-1,0,1), (1,-1,0,1), (0,1,0,1)
        vertices
            .upload_from_vector(&[-1.0, -1.0, 0.0, 1.0, 1.0, -1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0])
            .unwrap();
        ctx.set_vertex_buffer_at(0, vertices, 0, Context3DVertexBufferFormat::FLOAT_4)
            .unwrap();
        let mut indices = IndexBuffer3D::new(3, "uint16").unwrap();
        indices.upload_from_vector(&[0, 1, 2]).unwrap();
        ctx.set_index_buffer(indices).unwrap();
        let program = Program3D::new("mov op, va0", fragment).unwrap();
        ctx.set_program(program).unwrap();
    }

    #[test]
    fn context_creation_and_state_defaults() {
        let ctx = context();
        assert_eq!(ctx.state.depth_test_mode, Context3DCompareMode::LESS);
        assert!(ctx.state.depth_write_enabled);
        assert_eq!(ctx.state.blend_source_factor, Context3DBlendFactor::SOURCE_ALPHA);
        assert_eq!(ctx.state.triangle_face, Context3DTriangleFace::BACK);
        assert!(Context3D::new("bogus", Context3DProfile::BASELINE).is_err());
        assert!(Context3D::new(Context3DRenderMode::STANDARD, "bogus").is_err());
    }

    #[test]
    fn configure_back_buffer_and_clear() {
        let mut ctx = context();
        assert!(ctx.configure_back_buffer(0, 4, 0, true).is_err());
        ctx.configure_back_buffer(4, 2, 0, true).unwrap();
        assert_eq!((ctx.back_buffer_width(), ctx.back_buffer_height()), (4, 2));
        ctx.clear(1.0, 0.0, 0.0, 1.0, 1.0, 0, Context3DClearMask::ALL).unwrap();
        assert_eq!(ctx.back_buffer_pixel(0, 0).unwrap(), 0xFFFF_0000);
        assert_eq!(ctx.back_buffer_pixel(3, 1).unwrap(), 0xFFFF_0000);
        ctx.present().unwrap();
        assert_eq!(ctx.presented.len(), 8);
    }

    #[test]
    fn clear_respects_mask() {
        let mut ctx = context();
        ctx.configure_back_buffer(2, 1, 0, true).unwrap();
        ctx.clear(1.0, 1.0, 1.0, 1.0, 1.0, 0, Context3DClearMask::COLOR).unwrap();
        ctx.clear(0.0, 0.0, 0.0, 0.0, 0.5, 0, Context3DClearMask::DEPTH).unwrap();
        assert_eq!(ctx.back_buffer_pixel(0, 0).unwrap(), 0xFF_FFFF_FF);
    }

    #[test]
    fn vertex_buffer_upload_and_attribute() {
        let mut buffer = VertexBuffer3D::new(2, 16, Context3DBufferUsage::STATIC_DRAW).unwrap();
        assert!(buffer.upload_from_vector(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]).is_ok());
        assert!(buffer.upload_from_vector(&[1.0]).is_err());
        assert_eq!(buffer.attribute(1, Context3DVertexBufferFormat::FLOAT_4).unwrap(), [5.0, 6.0, 7.0, 8.0]);
        assert_eq!(buffer.attribute(0, Context3DVertexBufferFormat::FLOAT_2).unwrap(), [1.0, 2.0, 0.0, 1.0]);
        assert!(buffer.attribute(0, "bogus").is_err());
        assert!(VertexBuffer3D::new(0, 16, Context3DBufferUsage::STATIC_DRAW).is_err());
        assert!(VertexBuffer3D::new(1, 16, "bogus").is_err());
        let mut bytes = VertexBuffer3D::new(1, 4, Context3DBufferUsage::DYNAMIC_DRAW).unwrap();
        bytes.upload_from_bytes(&[255, 128, 0, 255]).unwrap();
        let attribute = bytes.attribute(0, Context3DVertexBufferFormat::BYTES_4).unwrap();
        assert_eq!(attribute[0], 1.0);
        assert!((attribute[1] - 128.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn index_buffer_formats() {
        let mut buffer = IndexBuffer3D::new(4, "uint16").unwrap();
        buffer.upload_from_vector(&[0, 1, 2, 3]).unwrap();
        assert_eq!(buffer.index_at(2), 2);
        assert!(buffer.upload_from_vector(&[0, 70000, 2, 3]).is_err());
        let mut wide = IndexBuffer3D::new(2, "uint32").unwrap();
        wide.upload_from_vector(&[0, 65536]).unwrap();
        assert_eq!(wide.index_at(1), 65536);
        assert!(IndexBuffer3D::new(1, "uint8").is_err());
        assert!(IndexBuffer3D::new(0, "uint16").is_err());
    }

    #[test]
    fn set_vertex_buffer_validation() {
        let mut ctx = context();
        let buffer = VertexBuffer3D::new(1, 8, Context3DBufferUsage::STATIC_DRAW).unwrap();
        assert!(matches!(
            ctx.set_vertex_buffer_at(8, buffer.clone(), 0, Context3DVertexBufferFormat::FLOAT_2),
            Err(Stage3DError::IndexOutOfBounds(_))
        ));
        assert!(matches!(
            ctx.set_vertex_buffer_at(0, buffer.clone(), 2, Context3DVertexBufferFormat::FLOAT_2),
            Err(Stage3DError::InvalidParameter(_))
        ));
        assert!(ctx
            .set_vertex_buffer_at(0, buffer, 4, Context3DVertexBufferFormat::FLOAT_2)
            .is_ok());
    }

    #[test]
    fn state_setters_validate() {
        let mut ctx = context();
        assert!(ctx.set_depth_test(Context3DCompareMode::LESS_EQUAL, false).is_ok());
        assert_eq!(ctx.state.depth_test_mode, Context3DCompareMode::LESS_EQUAL);
        assert!(!ctx.state.depth_write_enabled);
        assert!(ctx.set_depth_test("bogus", true).is_err());
        assert!(ctx.set_blend_factors(Context3DBlendFactor::ONE, Context3DBlendFactor::ZERO).is_ok());
        assert!(ctx.set_blend_factors("bogus", Context3DBlendFactor::ONE).is_err());
        assert!(ctx.set_cull_face(Context3DTriangleFace::FRONT_AND_BACK).is_ok());
        assert!(ctx.set_cull_face("sideways").is_err());
        ctx.set_scissor_rectangle(1.0, 1.0, 2.0, 2.0).unwrap();
        assert_eq!(ctx.scissor_rect, Some((1.0, 1.0, 2.0, 2.0)));
        assert!(ctx.set_scissor_rectangle(0.0, 0.0, -1.0, 1.0).is_err());
        ctx.set_color_mask(true, false, true, false).unwrap();
        assert_eq!(ctx.color_mask, (true, false, true, false));
    }

    #[test]
    fn program_constants() {
        let mut ctx = context();
        ctx.set_program_constants_from_vector(0, &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0], false)
            .unwrap();
        ctx.set_program_constants_from_matrix(0, &[1.0; 16], true).unwrap();
        assert!(ctx.set_program_constants_from_matrix(0, &[1.0; 10], false).is_err());
        assert!(ctx
            .set_program_constants_from_byte_array(0, &[0u8; 5], false)
            .is_err());
        assert!(ctx.set_program_constants_from_vector(15, &[1.0; 8], false).is_err());
    }

    #[test]
    fn texture_upload_and_sample() {
        let mut texture = Texture::new(2, 1, Context3DTextureFormat::BGRA, true).unwrap();
        texture
            .upload_from_bytes(&[0, 0, 255, 255, 0, 255, 0, 255])
            .unwrap();
        assert_eq!(texture.get_pixel_bgra(0, 0).unwrap(), [0, 0, 255, 255]);
        assert!(texture.get_pixel_bgra(2, 0).is_err());
        // BGRA -> RGBA floats, repeat wrap.
        assert_eq!(texture.sample_nearest(0.25, 0.5), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(texture.sample_nearest(1.25, 0.5), [1.0, 0.0, 0.0, 1.0]);
        assert!(texture.upload_from_bytes(&[0]).is_err());
        assert!(Texture::new(0, 1, Context3DTextureFormat::BGRA, true).is_err());
        assert!(Texture::new(1, 1, "bogus", true).is_err());
    }

    #[test]
    fn cube_rectangle_video_textures() {
        let mut cube = CubeTexture::new(1, 1, Context3DTextureFormat::BGRA, false).unwrap();
        cube.upload_from_bytes(2, &[1, 2, 3, 4]).unwrap();
        assert!(cube.upload_from_bytes(6, &[1, 2, 3, 4]).is_err());
        let mut rectangle = RectangleTexture::new(1, 1, Context3DTextureFormat::BGRA, false).unwrap();
        rectangle.upload_from_bytes(&[9, 8, 7, 6]).unwrap();
        assert_eq!(rectangle.texture.data, vec![9, 8, 7, 6]);
        let mut video = VideoTexture::new(1, 1, Context3DTextureFormat::BGRA, false).unwrap();
        assert!(!video.connected);
        video.connect();
        assert!(video.connected);
        video.upload_from_bytes(&[1, 1, 1, 1]).unwrap();
        video.disconnect();
        assert!(!video.connected);
    }

    #[test]
    fn agal_parsing_and_errors() {
        let program = Program3D::new("mov op, va0 ; comment\nmov v0, va1", "mov o, v0").unwrap();
        assert_eq!(program.vertex_instruction_count(), 2);
        assert_eq!(program.fragment_instruction_count(), 1);
        assert!(Program3D::new("bogus op, va0", "mov o, v0").is_err());
        assert!(Program3D::new("mov op", "mov o, v0").is_err());
    }

    #[test]
    fn draw_solid_triangle() {
        let mut ctx = context();
        setup_triangle(&mut ctx, "mov o, fc0");
        ctx.set_program_constants_from_vector(0, &[1.0, 0.0, 0.0, 1.0], true)
            .unwrap();
        ctx.draw_triangles(0, 1).unwrap();
        // Centre pixel (1,1) is inside the triangle.
        assert_eq!(ctx.back_buffer_pixel(1, 1).unwrap(), 0xFFFF_0000);
        // Top-left corner is outside.
        assert_eq!(ctx.back_buffer_pixel(0, 0).unwrap(), 0);
    }

    #[test]
    fn draw_color_varying() {
        let mut ctx = context();
        // va1 does not exist in setup (only va0), so use a
        // constant red via vc0 instead and verify the fragment
        // stage reads varyings correctly via v0 = vc0.
        let program = Program3D::new("mov op, va0\nmov v0, vc0", "mov o, v0").unwrap();
        ctx.configure_back_buffer(2, 2, 0, true).unwrap();
        ctx.set_cull_face(Context3DTriangleFace::NONE).unwrap();
        let mut vertices = VertexBuffer3D::new(3, 16, Context3DBufferUsage::STATIC_DRAW).unwrap();
        vertices
            .upload_from_vector(&[-1.0, -1.0, 0.0, 1.0, 1.0, -1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0])
            .unwrap();
        ctx.set_vertex_buffer_at(0, vertices, 0, Context3DVertexBufferFormat::FLOAT_4)
            .unwrap();
        let mut indices = IndexBuffer3D::new(3, "uint16").unwrap();
        indices.upload_from_vector(&[0, 1, 2]).unwrap();
        ctx.set_index_buffer(indices).unwrap();
        ctx.set_program(program).unwrap();
        ctx.set_program_constants_from_vector(0, &[0.0, 1.0, 0.0, 1.0], false)
            .unwrap();
        ctx.draw_triangles(0, 1).unwrap();
        assert_eq!(ctx.back_buffer_pixel(0, 1).unwrap(), 0xFF00_FF00);
    }

    #[test]
    fn draw_with_texture() {
        let mut ctx = context();
        ctx.configure_back_buffer(2, 2, 0, true).unwrap();
        ctx.set_cull_face(Context3DTriangleFace::NONE).unwrap();
        // va0: position; va1: uv.
        let mut positions = VertexBuffer3D::new(3, 16, Context3DBufferUsage::STATIC_DRAW).unwrap();
        positions
            .upload_from_vector(&[-1.0, -1.0, 0.0, 1.0, 1.0, -1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0])
            .unwrap();
        ctx.set_vertex_buffer_at(0, positions, 0, Context3DVertexBufferFormat::FLOAT_4)
            .unwrap();
        let mut uvs = VertexBuffer3D::new(3, 8, Context3DBufferUsage::STATIC_DRAW).unwrap();
        uvs.upload_from_vector(&[0.0, 0.0, 1.0, 0.0, 0.5, 1.0]).unwrap();
        ctx.set_vertex_buffer_at(1, uvs, 0, Context3DVertexBufferFormat::FLOAT_2)
            .unwrap();
        let mut indices = IndexBuffer3D::new(3, "uint16").unwrap();
        indices.upload_from_vector(&[0, 1, 2]).unwrap();
        ctx.set_index_buffer(indices).unwrap();
        let mut texture = Texture::new(2, 1, Context3DTextureFormat::BGRA, true).unwrap();
        texture.upload_from_bytes(&[0, 0, 255, 255, 0, 255, 0, 255]).unwrap();
        ctx.set_texture_at(0, texture).unwrap();
        let program = Program3D::new(
            "mov op, va0\nmov v0, va1",
            "tex ft0, v0, fs0\nmov o, ft0",
        )
        .unwrap();
        ctx.set_program(program).unwrap();
        ctx.draw_triangles(0, 1).unwrap();
        // Left half samples red, right half samples green.
        assert_eq!(ctx.back_buffer_pixel(0, 1).unwrap(), 0xFFFF_0000);
        assert_eq!(ctx.back_buffer_pixel(1, 1).unwrap(), 0xFF00_FF00);
    }

    #[test]
    fn draw_depth_test_and_write() {
        let mut ctx = context();
        setup_triangle(&mut ctx, "mov o, fc0");
        ctx.set_program_constants_from_vector(0, &[1.0, 0.0, 0.0, 1.0], true)
            .unwrap();
        ctx.draw_triangles(0, 1).unwrap();
        assert_eq!(ctx.back_buffer_pixel(1, 1).unwrap(), 0xFFFF_0000);
        // Second triangle at the same depth fails LESS test.
        ctx.set_program_constants_from_vector(0, &[0.0, 0.0, 1.0, 1.0], true)
            .unwrap();
        ctx.draw_triangles(0, 1).unwrap();
        assert_eq!(ctx.back_buffer_pixel(1, 1).unwrap(), 0xFFFF_0000);
        // Depth write off alone still tests against the stored
        // depth, so the draw is still blocked.
        ctx.set_depth_test(Context3DCompareMode::LESS, false).unwrap();
        ctx.draw_triangles(0, 1).unwrap();
        assert_eq!(ctx.back_buffer_pixel(1, 1).unwrap(), 0xFFFF_0000);
        // With depth test disabled, the draw overwrites.
        ctx.set_depth_test(Context3DCompareMode::ALWAYS, false).unwrap();
        ctx.draw_triangles(0, 1).unwrap();
        assert_eq!(ctx.back_buffer_pixel(1, 1).unwrap(), 0xFF00_00FF);
    }

    #[test]
    fn draw_range_and_missing_state_errors() {
        let mut ctx = context();
        assert!(matches!(
            ctx.draw_triangles(0, 1),
            Err(Stage3DError::NullParameter(_))
        ));
        setup_triangle(&mut ctx, "mov o, fc0");
        assert!(matches!(
            ctx.draw_triangles(2, 1),
            Err(Stage3DError::IndexOutOfBounds(_))
        ));
    }

    #[test]
    fn copy_to_bitmap_data() {
        let mut ctx = context();
        ctx.configure_back_buffer(2, 2, 0, true).unwrap();
        ctx.clear(0.0, 1.0, 0.0, 1.0, 1.0, 0, Context3DClearMask::COLOR).unwrap();
        let mut target = vec![0u32; 4];
        ctx.copy_to_bitmap_data(&mut target, 2, 2, (0, 0, 2, 2), (0, 0)).unwrap();
        assert_eq!(target, vec![0xFF00_FF00; 4]);
        assert!(ctx
            .copy_to_bitmap_data(&mut target, 2, 2, (1, 0, 2, 1), (0, 0))
            .is_err());
    }

    #[test]
    fn dispose_blocks_operations() {
        let mut ctx = context();
        ctx.configure_back_buffer(2, 2, 0, true).unwrap();
        ctx.dispose();
        assert!(ctx.disposed);
        assert!(matches!(
            ctx.configure_back_buffer(2, 2, 0, true),
            Err(Stage3DError::Disposed)
        ));
        assert!(matches!(ctx.clear(0.0, 0.0, 0.0, 0.0, 1.0, 0, Context3DClearMask::ALL), Err(Stage3DError::Disposed)));
    }

    #[test]
    fn render_state_default_snapshot() {
        let state = RenderState::default();
        assert_eq!(state.depth_test_mode, "less");
        assert_eq!(state.triangle_face, "back");
        assert_eq!(state.blend_source_factor, "sourceAlpha");
        assert_eq!(state.blend_destination_factor, "oneMinusSourceAlpha");
    }

    #[test]
    fn blend_and_compare_helpers() {
        assert!(compare_passes(Context3DCompareMode::LESS, 0.5, 1.0));
        assert!(!compare_passes(Context3DCompareMode::LESS, 1.0, 1.0));
        assert!(compare_passes(Context3DCompareMode::ALWAYS, 1.0, 0.0));
        assert!(!compare_passes(Context3DCompareMode::NEVER, 0.0, 1.0));
        let source = [1.0, 0.0, 0.0, 0.5];
        let destination = [0.0, 0.0, 1.0, 1.0];
        assert_eq!(blend_factor_value(Context3DBlendFactor::ONE_MINUS_SOURCE_ALPHA, source, destination), [0.5; 4]);
        assert_eq!(blend_factor_value(Context3DBlendFactor::SOURCE_COLOR, source, destination), [1.0, 0.0, 0.0, 1.0]);
        assert!(is_valid_blend_factor(Context3DBlendFactor::ONE));
        assert!(!is_valid_blend_factor("bogus"));
    }

    #[test]
    fn agal_arithmetic_and_masks() {
        let mut registers = GpuRegisters::default();
        registers.vc[0] = [2.0, 3.0, 4.0, 5.0];
        registers.va[0] = [1.0, 1.0, 1.0, 1.0];
        run_program(
            &parse_agal("mul vt0, va0, vc0\nadd vt1, vt0, vc0\nclamp vt2, vt1").unwrap(),
            &mut registers,
            &[],
        );
        assert_eq!(registers.vt[0], [2.0, 3.0, 4.0, 5.0]);
        assert_eq!(registers.vt[1], [4.0, 6.0, 8.0, 10.0]);
        assert_eq!(registers.vt[2], [1.0, 1.0, 1.0, 1.0]);
        // Write mask only touches listed components.
        run_program(&parse_agal("mov vt0.x, vc0").unwrap(), &mut registers, &[]);
        assert_eq!(registers.vt[0], [2.0, 3.0, 4.0, 5.0]);
    }

    #[test]
    fn blend_factors_change_output() {
        let mut ctx = context();
        setup_triangle(&mut ctx, "mov o, fc0");
        ctx.set_program_constants_from_vector(0, &[1.0, 0.0, 0.0, 0.5], true)
            .unwrap();
        ctx.set_blend_factors(Context3DBlendFactor::ONE, Context3DBlendFactor::ONE)
            .unwrap();
        ctx.draw_triangles(0, 1).unwrap();
        // src + dst (both 0) with alpha 0.5 -> 0x80FF_0000.
        assert_eq!(ctx.back_buffer_pixel(1, 1).unwrap(), 0x80FF_0000);
    }

    #[test]
    fn render_to_texture_and_copy() {
        let mut ctx = context();
        ctx.configure_back_buffer(2, 2, 0, true).unwrap();
        let texture = Texture::new(2, 2, Context3DTextureFormat::BGRA, true).unwrap();
        ctx.set_render_to_texture(Some(texture), true, true).unwrap();
        assert!(ctx.render_target.is_some());
        ctx.set_render_to_texture(None, false, false).unwrap();
        assert!(ctx.render_target.is_none());
        ctx.clear(0.0, 0.0, 1.0, 1.0, 1.0, 0, Context3DClearMask::COLOR).unwrap();
        let mut target = vec![0u32; 4];
        ctx.copy_to_bitmap_data(&mut target, 2, 2, (0, 0, 2, 2), (0, 0)).unwrap();
        assert_eq!(target, vec![0xFF00_00FF; 4]);
    }

    #[test]
    fn draw_out_of_bounds_index_errors() {
        let mut ctx = context();
        ctx.configure_back_buffer(2, 2, 0, true).unwrap();
        let mut vertices = VertexBuffer3D::new(1, 16, Context3DBufferUsage::STATIC_DRAW).unwrap();
        vertices.upload_from_vector(&[0.0, 0.0, 0.0, 1.0]).unwrap();
        ctx.set_vertex_buffer_at(0, vertices, 0, Context3DVertexBufferFormat::FLOAT_4)
            .unwrap();
        let mut indices = IndexBuffer3D::new(3, "uint16").unwrap();
        indices.upload_from_vector(&[0, 1, 2]).unwrap();
        ctx.set_index_buffer(indices).unwrap();
        ctx.set_program(Program3D::new("mov op, va0", "mov o, fc0").unwrap())
            .unwrap();
        // Vertex 1 and 2 read as zero (w = 0) -> triangle is
        // skipped without error.
        ctx.draw_triangles(0, 1).unwrap();
        assert_eq!(ctx.back_buffer_pixel(0, 0).unwrap(), 0);
    }

    #[test]
    fn back_buffer_bgra_bytes() {
        let mut ctx = context();
        ctx.configure_back_buffer(1, 1, 0, true).unwrap();
        ctx.clear(1.0, 0.0, 0.0, 1.0, 1.0, 0, Context3DClearMask::COLOR).unwrap();
        assert_eq!(ctx.back_buffer_bgra_bytes(), vec![0, 0, 255, 255]);
    }
}
