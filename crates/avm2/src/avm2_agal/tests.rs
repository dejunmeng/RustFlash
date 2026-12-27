#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(source: &str) -> Vec<u8> {
        assemble_bytes(source, ShaderType::Vertex, 1, false).unwrap()
    }

    #[test]
    fn corpus_vertex_shaders_encode_exactly() {
        // tools/ruffle_ref/tests/tests/swfs/avm2/agal_compiler
        let bytes = vertex("m44 op, va0, vc0    \nmov v0, va1");
        assert_eq!(
            bytes,
            vec![
                160, 1, 0, 0, 0, 161, 0, // header
                24, 0, 0, 0, 0, 0, 15, 3, 0, 0, 0, 228, 0, 0, 0, 0, 0, 0, 0, 228, 1, 0, 0, 0, // m44
                0, 0, 0, 0, 0, 0, 15, 4, 1, 0, 0, 228, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // mov v0, va1
            ]
        );
        let bytes = vertex("mov op, va0    \nmov v0, va1");
        assert_eq!(
            bytes,
            vec![
                160, 1, 0, 0, 0, 161, 0, // header
                0, 0, 0, 0, 0, 0, 15, 3, 0, 0, 0, 228, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // mov op, va0
                0, 0, 0, 0, 0, 0, 15, 4, 1, 0, 0, 228, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // mov v0, va1
            ]
        );
    }

    #[test]
    fn corpus_fragment_shader_encodes_exactly() {
        let bytes =
            assemble_bytes("mov oc, v0", ShaderType::Fragment, 1, false).unwrap();
        assert_eq!(
            bytes,
            vec![
                160, 1, 0, 0, 0, 161, 1, 0, 0, 0, 0, 0, 0, 15, 3, 0, 0, 0, 228, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
            ]
        );
    }

    #[test]
    fn header_and_instruction_shape() {
        let program = assemble("add vt0, vc0, vc1", ShaderType::Vertex, 1, false).unwrap();
        let bytes = program.encode();
        assert_eq!(&bytes[..7], &[0xa0, 1, 0, 0, 0, 0xa1, 0]);
        assert_eq!(bytes.len(), 7 + 24);
        assert_eq!(bytes[7], 0x01); // ADD
        assert_eq!(&bytes[11..15], &[0, 0, 15, 2]); // vt0, mask 0xf, Temporary
        assert_eq!(validate_program(&bytes), Ok(()));
    }

    #[test]
    fn write_masks_and_swizzles() {
        let program = assemble("mov vt0.xy, vc0.zyx", ShaderType::Vertex, 1, false).unwrap();
        let instruction = &program.instructions[0];
        assert_eq!(instruction.dest.unwrap().write_mask, 0x3);
        assert_eq!(instruction.sources[0].swizzle, [2, 1, 0, 0]);
        assert_eq!(instruction.sources[0].swizzle_byte(), 2 | (1 << 2));
        // Trailing components repeat the last one.
        let program = assemble("mov vt0, vc0.x", ShaderType::Vertex, 1, false).unwrap();
        assert_eq!(program.instructions[0].sources[0].swizzle, [0, 0, 0, 0]);
    }

    #[test]
    fn relative_addressing() {
        let program = assemble("mov op, vc[va0.x + 3]", ShaderType::Vertex, 1, false).unwrap();
        let source = program.instructions[0].sources[0];
        assert_eq!(source.reg, RegType::Constant);
        assert_eq!(source.index, 0);
        assert_eq!(
            source.indirect,
            Some(Indirect {
                reg: RegType::Attribute,
                select: 0,
                offset: 3,
            })
        );
        // The base index comes from the index register's digits.
        let program = assemble("mov op, vc[va2.y + 1]", ShaderType::Vertex, 1, false).unwrap();
        assert_eq!(program.instructions[0].sources[0].index, 2);
        assert_eq!(program.instructions[0].sources[0].indirect.unwrap().select, 1);
    }

    #[test]
    fn relative_rejected_in_fragment_and_as_dest() {
        let error = assemble("mov ft0, fc[fc0.x + 1]", ShaderType::Fragment, 1, false)
            .unwrap_err();
        assert!(error.to_string().contains("relative adressing not allowed in fragment"));
        let error = assemble("mov vt[va0.x + 1], vc0", ShaderType::Vertex, 1, false).unwrap_err();
        assert!(error.to_string().contains("relative can not be destination"));
    }

    #[test]
    fn source_modifiers() {
        let program = assemble(
            "mov vt0, -vc0\nmov vt1, abs(vc0)\nmov vt2, sat(vc0)\nmov vt3, neg(vc0)",
            ShaderType::Vertex,
            1,
            false,
        )
        .unwrap();
        assert_eq!(
            program.instructions[0].sources[0].modifier,
            SourceModifier::Neg
        );
        assert_eq!(
            program.instructions[1].sources[0].modifier,
            SourceModifier::Abs
        );
        assert_eq!(
            program.instructions[2].sources[0].modifier,
            SourceModifier::Sat
        );
        assert_eq!(
            program.instructions[3].sources[0].modifier,
            SourceModifier::Neg
        );
        // Modifier bits 2-3 of the source rel word (second
        // instruction's source starts at header + 24 + opcode + dest).
        let bytes = program.encode();
        let rel_word = u16::from_le_bytes([bytes[7 + 24 + 4 + 4 + 6], bytes[7 + 24 + 4 + 4 + 7]]);
        assert_eq!((rel_word >> 2) & 3, 2, "abs modifier bits");
    }

    #[test]
    fn operand_count_and_register_errors() {
        let error = assemble("add vt0, vc0", ShaderType::Vertex, 1, false).unwrap_err();
        assert!(error
            .to_string()
            .contains("error: wrong number of operands. found 2 but expected 3."));
        let error = assemble("mov vt0, vc128", ShaderType::Vertex, 1, false).unwrap_err();
        assert!(error.to_string().contains("index exceeds limit of 128."));
        let error = assemble("mov ft0, vc0", ShaderType::Fragment, 1, false).unwrap_err();
        assert!(error.to_string().contains("only allowed in vertex programs."));
        let error = assemble("mov vt0, fc0", ShaderType::Vertex, 1, false).unwrap_err();
        assert!(error.to_string().contains("only allowed in fragment programs."));
        let error = assemble("mov vt0, zz0", ShaderType::Vertex, 1, false).unwrap_err();
        assert!(error.to_string().contains("could not find register name"));
    }

    #[test]
    fn version_and_program_type_restrictions() {
        let error = assemble("ddx ft0, v0", ShaderType::Fragment, 1, false).unwrap_err();
        assert!(error.to_string().contains("error: opcode requires version 2."));
        let error = assemble("tex ft0, v0, fs0 <2d>", ShaderType::Vertex, 1, false).unwrap_err();
        assert!(error
            .to_string()
            .contains("error: opcode is only allowed in fragment programs."));
        let error = assemble("tld vt0, v0, vs0 <2d>", ShaderType::Fragment, 1, false).unwrap_err();
        assert!(error
            .to_string()
            .contains("error: opcode is only allowed in vertex programs."));
        // Version 2 ddx assembles fine.
        assemble("ddx ft0, v0", ShaderType::Fragment, 2, false).unwrap();
    }

    #[test]
    fn texture_sampler_options_encode() {
        let program = assemble(
            "tex ft0, v0, fs0 <2d,repeat,linear,mipnone>",
            ShaderType::Fragment,
            1,
            false,
        )
        .unwrap();
        let sampler = program.instructions[0].sampler.unwrap();
        assert_eq!(sampler.reg, RegType::Sampler);
        assert_eq!(sampler.index, 0);
        // dim 0, repeat 1 << 20, filter 1 << 28, mipmap 0, base 5
        assert_eq!(sampler.bits, 5 | (1 << 20) | (1 << 28));
        // Bias from a numeric option.
        let program = assemble("tex ft0, v0, fs0 <2d,repeat,nearest,mipnone,0.5>", ShaderType::Fragment, 1, false).unwrap();
        assert_eq!(program.instructions[0].sampler.unwrap().bias, 0.5);
        assert_eq!(validate_program(&program.encode()), Ok(()));
    }

    #[test]
    fn disassemble_roundtrip() {
        let source = "m44 op, va0, vc0\nmov v0, va1\nmov vt0.xy, -vc[va0.x + 3].zy";
        let bytes = assemble_bytes(source, ShaderType::Vertex, 1, false).unwrap();
        let text = disassemble(&bytes).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "m44 vo0, va0, vc0");
        assert_eq!(lines[1], "mov vi0, va1");
        assert_eq!(lines[2], "mov vt0.xy, -vc[va0.x + 3].zy");
    }

    #[test]
    fn disassemble_fragment_and_texture() {
        let bytes = assemble_bytes(
            "tex ft0, v0, fs0 <2d,repeat,linear,mipnone>\nmov oc, ft0",
            ShaderType::Fragment,
            1,
            false,
        )
        .unwrap();
        let text = disassemble(&bytes).unwrap();
        assert_eq!(
            text,
            "tex ft0, vi0, fs0 <2d,repeat,linear,mipnone>\nmov fo0, ft0"
        );
    }

    #[test]
    fn validate_upload_errors_from_corpus() {
        // Invalid opcode 255.
        let mut bytes = vec![0xa0, 1, 0, 0, 0, 0xa1, 1];
        bytes.extend_from_slice(&0xFFu32.to_le_bytes());
        bytes.extend_from_slice(&[0; 20]);
        let error = validate_program(&bytes).unwrap_err();
        assert_eq!(
            error.to_string(),
            "AGAL validation failed: Invalid opcode, value out of range: 255 at token 1 of fragment program."
        );
        // Empty program.
        assert_eq!(
            validate_program(&[]).unwrap_err().to_string(),
            "AGAL validation failed: Program size below minimum length for  program."
        );
        // Bad magic.
        let mut bytes = vec![0xFF];
        bytes.extend_from_slice(&[0; 30]);
        assert_eq!(
            validate_program(&bytes).unwrap_err().to_string(),
            "Programs must be in little endian format."
        );
        // Truncated (10 bytes, valid header prefix).
        let bytes = vec![0xa0, 1, 0, 0, 0, 0xa1, 1];
        assert!(matches!(
            validate_program(&bytes),
            Err(AgalError::MinimumLength(_))
        ));
    }

    #[test]
    fn validate_register_rules() {
        // Reading from an output register as a source.
        let mut bytes = vec![0xa0, 1, 0, 0, 0, 0xa1, 1];
        bytes.extend_from_slice(&0u32.to_le_bytes()); // mov
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.push(15);
        bytes.push(2); // dest ft0
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.push(0);
        bytes.push(0xe4);
        bytes.push(3); // source oc (Output)
        bytes.push(0);
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&[0; 8]);
        let error = validate_program(&bytes).unwrap_err();
        assert!(error.to_string().contains("Can not read from output register for source operand 1"));
        // Writing to a constant register.
        let mut bytes = vec![0xa0, 1, 0, 0, 0, 0xa1, 1];
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.push(15);
        bytes.push(1); // dest fc0
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.push(0);
        bytes.push(0xe4);
        bytes.push(1);
        bytes.push(0);
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&[0; 8]);
        let error = validate_program(&bytes).unwrap_err();
        assert!(error.to_string().contains("Constant registers can not be written to"));
    }

    #[test]
    fn validate_sampler_config_mismatch() {
        let vertex = assemble_bytes("mov op, va0", ShaderType::Vertex, 1, false).unwrap();
        let _ = vertex;
        let fragment = assemble_bytes(
            "tex ft0, v0, fs0 <2d,repeat,linear,mipnone>\ntex ft1, v0, fs0 <2d,repeat,linear,mipnearest>\nadd oc, ft0, ft1",
            ShaderType::Fragment,
            1,
            false,
        )
        .unwrap();
        let error = validate_program(&fragment).unwrap_err();
        assert_eq!(
            error.to_string(),
            "AGAL validation failed: Second use of sampler register needs to specify the exact same properties. At token 2 of fragment program."
        );
    }

    #[test]
    fn validate_indirect_rules() {
        // Indirect in a fragment shader.
        let mut bytes = vec![0xa0, 1, 0, 0, 0, 0xa1, 1];
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.push(15);
        bytes.push(3); // dest oc
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.push(0);
        bytes.push(0xe4);
        bytes.push(2); // source ft0
        bytes.push(1); // rel type Constant
        bytes.extend_from_slice(&(0x8000u16).to_le_bytes()); // indirect flag
        bytes.extend_from_slice(&[0; 8]);
        let error = validate_program(&bytes).unwrap_err();
        assert!(error.to_string().contains("Indirect addressing only allowed in vertex programs"));
    }

    #[test]
    fn nesting_validation() {
        let error = assemble("ife vc0.x, vc1.x\neif", ShaderType::Fragment, 1, false)
            .unwrap_err();
        assert!(error.to_string().contains("error: opcode requires version 2."));
        let error = assemble("eif", ShaderType::Fragment, 2, false).unwrap_err();
        assert!(error.to_string().contains("eif without opening if condition."));
        let error = assemble("ife fc0.x, fc1.x", ShaderType::Fragment, 2, false).unwrap_err();
        assert!(error.to_string().contains("open conditional block at end"));
    }

    #[test]
    fn comments_and_blank_lines_skipped() {
        let program = assemble(
            "// just a comment\n\nmov op, va0 // trailing comment\nmov v0, va1",
            ShaderType::Vertex,
            1,
            false,
        )
        .unwrap();
        assert_eq!(program.instructions.len(), 2);
    }
}
