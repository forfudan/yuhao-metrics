//! 字根碼：一個字根的編碼切成三段。

/// 字根碼的一段。名字是位置，不是音韻：`a` 是第一碼（大碼），`z` 是末碼，`b` 是中間
/// 那一碼。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "toml", derive(serde::Deserialize))]
#[cfg_attr(feature = "toml", serde(rename_all = "lowercase"))]
pub enum Field {
    A,
    B,
    Z,
}

impl Field {
    pub const ALL: [Field; 3] = [Field::A, Field::B, Field::Z];

    pub fn index(self) -> usize {
        self as usize
    }

    /// 碼長為 `len` 的字根有哪幾段，按 [`RootCode::parse`] 的讀法。
    pub fn present(len: usize) -> &'static [Field] {
        match len {
            0 => &[],
            1 => &[Field::A],
            2 => &[Field::A, Field::Z],
            _ => &[Field::A, Field::B, Field::Z],
        }
    }
}

/// 字根碼可能的四種形狀，短的在前。兩碼字根有兩種：第二碼可以是 `z`，也可以是 `b`。
pub const SHAPES: [&[Field]; 4] = [
    &[Field::A],
    &[Field::A, Field::Z],
    &[Field::A, Field::B],
    &[Field::A, Field::B, Field::Z],
];

/// 切成三段的字根碼。`0` 表示沒有這一段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct RootCode {
    pub a: u8,
    pub b: u8,
    pub z: u8,
}

impl RootCode {
    /// 切開 `ksi`、`do`、`f` 這樣的碼：三碼是 `abz`，兩碼是 `az`，一碼是 `a`。超過三碼
    /// 的部分不讀。大小寫照抄。
    ///
    /// 兩碼字根若是 `ab` 形，從字面看不出來，要用 [`RootCode::from_shape`]。
    pub fn parse(code: &str) -> Self {
        match *code.as_bytes() {
            [] => Self::default(),
            [a] => Self { a, b: 0, z: 0 },
            [a, z] => Self { a, b: 0, z },
            [a, b, z, ..] => Self { a, b, z },
        }
    }

    /// 由三段字母建立，只留 `shape`（[`SHAPES`] 之一）裏有的段。
    pub fn from_shape(a: u8, b: u8, z: u8, shape: &[Field]) -> Self {
        let keep = |field, byte| if shape.contains(&field) { byte } else { 0 };
        Self {
            a: keep(Field::A, a),
            b: keep(Field::B, b),
            z: keep(Field::Z, z),
        }
    }

    /// 這個字根是哪一種形狀。沒有大碼的不屬於任何一種，返回空。
    pub fn shape(self) -> &'static [Field] {
        match (self.a != 0, self.b != 0, self.z != 0) {
            (false, _, _) => &[],
            (true, false, false) => SHAPES[0],
            (true, false, true) => SHAPES[1],
            (true, true, false) => SHAPES[2],
            (true, true, true) => SHAPES[3],
        }
    }

    /// 有幾碼。
    pub fn len(self) -> usize {
        Field::ALL.iter().filter(|f| self.field(**f) != 0).count()
    }

    /// 沒有大碼，即這個字根沒有碼。
    pub fn is_empty(self) -> bool {
        self.a == 0
    }

    /// 寫回字串，段與段之間不留空。
    pub fn to_code(self) -> String {
        [self.a, self.b, self.z]
            .into_iter()
            .filter(|byte| *byte != 0)
            .map(char::from)
            .collect()
    }

    /// 某一段的字母，沒有就是 `0`。
    pub fn field(self, field: Field) -> u8 {
        match field {
            Field::A => self.a,
            Field::B => self.b,
            Field::Z => self.z,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_fill_a_then_z_then_b() {
        assert_eq!(
            RootCode::parse("ksi"),
            RootCode {
                a: b'k',
                b: b's',
                z: b'i'
            }
        );
        assert_eq!(
            RootCode::parse("do"),
            RootCode {
                a: b'd',
                b: 0,
                z: b'o'
            }
        );
        assert_eq!(
            RootCode::parse("f"),
            RootCode {
                a: b'f',
                b: 0,
                z: 0
            }
        );
        assert!(RootCode::parse("").is_empty());
        for code in ["ksi", "do", "f", ""] {
            assert_eq!(RootCode::parse(code).to_code(), code);
            assert_eq!(RootCode::parse(code).len(), code.len());
        }
    }

    #[test]
    fn a_two_letter_code_can_have_either_shape() {
        let ab = RootCode::from_shape(b'k', b's', b'i', SHAPES[2]);
        assert_eq!((ab.to_code().as_str(), ab.shape()), ("ks", SHAPES[2]));
        let az = RootCode::from_shape(b'k', b's', b'i', SHAPES[1]);
        assert_eq!((az.to_code().as_str(), az.shape()), ("ki", SHAPES[1]));
    }
}
