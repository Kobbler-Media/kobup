#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Reference(u32),
    String(String),
    Float(f32),
    /// Dimensions keep their number and drop the unit: launcher icons are authored in dp.
    Dimension(f32),
    Fraction(f32),
    Int(i32),
    Color(u32),
}

impl Value {
    /// `Res_value` from ResourceTypes.h.
    pub fn decode(kind: u8, data: u32, strings: &[String]) -> Option<Self> {
        Some(match kind {
            0x01 | 0x07 => Self::Reference(data),
            0x03 => Self::String(strings.get(data as usize)?.clone()),
            0x04 => Self::Float(f32::from_bits(data)),
            0x05 => Self::Dimension(complex(data)),
            0x06 => Self::Fraction(complex(data)),
            0x1c..=0x1f => Self::Color(data),
            0x10..=0x1b => Self::Int(data as i32),
            _ => return None,
        })
    }

    pub fn number(&self) -> Option<f32> {
        match self {
            Self::Float(n) | Self::Dimension(n) | Self::Fraction(n) => Some(*n),
            Self::Int(n) => Some(*n as f32),
            _ => None,
        }
    }
}

/// A 24-bit mantissa whose fixed-point position comes from two radix bits.
fn complex(data: u32) -> f32 {
    const RADIX: [f32; 4] = [
        1.0 / 256.0,
        1.0 / (1 << 15) as f32,
        1.0 / (1 << 23) as f32,
        1.0 / (1u32 << 31) as f32,
    ];
    (data & 0xffff_ff00) as i32 as f32 * RADIX[((data >> 4) & 3) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_complex_dimensions() {
        for (data, expected) in [
            (0x0000_6c01, 108.0),
            (0x0000_1001, 16.0),
            (0xffff_f001, -16.0),
        ] {
            assert_eq!(
                Value::decode(0x05, data, &[]),
                Some(Value::Dimension(expected))
            );
        }
    }
}
