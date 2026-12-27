//! 失效标志与合并。

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct DirtyFlags(u8);

impl DirtyFlags {
    pub const NONE: DirtyFlags = DirtyFlags(0);
    pub const PROPERTIES: DirtyFlags = DirtyFlags(1 << 0);
    pub const MEASURE: DirtyFlags = DirtyFlags(1 << 1);
    pub const SIZE: DirtyFlags = DirtyFlags(1 << 2);
    pub const DISPLAY_LIST: DirtyFlags = DirtyFlags(1 << 3);
    pub const ALL: DirtyFlags = DirtyFlags(0x0F);

    pub const fn bits(self) -> u8 {
        self.0
    }
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
    pub const fn contains(self, other: DirtyFlags) -> bool {
        self.0 & other.0 == other.0
    }
    pub fn insert(&mut self, other: DirtyFlags) {
        self.0 |= other.0;
    }
    pub fn remove(&mut self, other: DirtyFlags) {
        self.0 &= !other.0;
    }
    pub fn union(self, other: DirtyFlags) -> DirtyFlags {
        DirtyFlags(self.0 | other.0)
    }
    pub fn clear(&mut self) {
        self.0 = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_merging() {
        let mut d = DirtyFlags::PROPERTIES;
        d.insert(DirtyFlags::MEASURE);
        assert!(d.contains(DirtyFlags::PROPERTIES));
        assert!(d.contains(DirtyFlags::MEASURE));
        assert!(!d.contains(DirtyFlags::DISPLAY_LIST));
        assert_eq!(
            d.union(DirtyFlags::DISPLAY_LIST),
            DirtyFlags::PROPERTIES
                .union(DirtyFlags::MEASURE)
                .union(DirtyFlags::DISPLAY_LIST)
        );
        d.clear();
        assert!(d.is_empty());
    }
}
