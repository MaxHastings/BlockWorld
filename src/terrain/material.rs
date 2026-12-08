#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    GrassTop,
    GrassSide,
    Dirt,
    Stone,
    Andesite,
    Snow,
    SnowSide,
    TallGrass,
    Dandelion,
    OxeyeDaisy,
    Cornflower,
    SpruceLog,
    SpruceLogTop,
    SpruceLeaves,
    Sand,
    Gravel,
    Bedrock,
    OakLog,
    OakLeaves,
    OakLogTop,
    BirchLog,
    BirchLeaves,
    BirchLogTop,
    Water,
    Torch,
    CoalOre,
    IronOre,
    GoldOre,
    LapisOre,
    DiamondOre,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadowPolicy {
    Opaque,
    AlphaTested,
    None,
}

/// Rendering/physics class of a block: how the mesher culls it, how the
/// shader treats it, and how physics interacts with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockClass {
    /// Full cube that hides neighboring faces (stone, dirt, sand, wood...).
    Opaque,
    /// Alpha-tested cube (leaves): hides nothing, cuts out in the shader.
    Cutout,
    /// Liquid (water): translucent pass, non-solid for physics and raycasts.
    Liquid,
    /// Cross-quad plant overlay (grass, flowers): wind-swayed, non-shadowing.
    Plant,
}

// Shared by shader generation and conservative CPU deformation bounds.
pub const WIND_AMPLITUDE: [f32; 2] = [0.045, 0.025];

impl Material {
    pub const ALL: [Self; 30] = [
        Self::GrassTop,
        Self::GrassSide,
        Self::Dirt,
        Self::Stone,
        Self::Andesite,
        Self::Snow,
        Self::SnowSide,
        Self::TallGrass,
        Self::Dandelion,
        Self::OxeyeDaisy,
        Self::Cornflower,
        Self::SpruceLog,
        Self::SpruceLogTop,
        Self::SpruceLeaves,
        Self::Sand,
        Self::Gravel,
        Self::Bedrock,
        Self::OakLog,
        Self::OakLeaves,
        Self::OakLogTop,
        Self::BirchLog,
        Self::BirchLeaves,
        Self::BirchLogTop,
        Self::Water,
        Self::Torch,
        Self::CoalOre,
        Self::IronOre,
        Self::GoldOre,
        Self::LapisOre,
        Self::DiamondOre,
    ];

    pub const fn class(self) -> BlockClass {
        match self {
            Self::TallGrass | Self::Dandelion | Self::OxeyeDaisy | Self::Cornflower => {
                BlockClass::Plant
            }
            Self::SpruceLeaves | Self::OakLeaves | Self::BirchLeaves | Self::Torch => {
                BlockClass::Cutout
            }
            Self::Water => BlockClass::Liquid,
            _ => BlockClass::Opaque,
        }
    }

    pub fn wind(self) -> bool {
        self.class() == BlockClass::Plant
    }

    pub fn alpha_test(self) -> bool {
        matches!(self.class(), BlockClass::Plant | BlockClass::Cutout)
    }

    pub fn shadow_policy(self) -> ShadowPolicy {
        if self == Self::Torch {
            return ShadowPolicy::None;
        }
        match self.class() {
            BlockClass::Plant | BlockClass::Liquid => ShadowPolicy::None,
            BlockClass::Cutout => ShadowPolicy::AlphaTested,
            BlockClass::Opaque => ShadowPolicy::Opaque,
        }
    }

    pub fn from(id: u32) -> Self {
        match id {
            0 => Self::GrassTop,
            1 => Self::GrassSide,
            2 => Self::Dirt,
            3 => Self::Stone,
            4 => Self::Andesite,
            5 => Self::Snow,
            6 => Self::SnowSide,
            7 => Self::TallGrass,
            8 => Self::Dandelion,
            9 => Self::OxeyeDaisy,
            10 => Self::Cornflower,
            11 => Self::SpruceLog,
            12 => Self::SpruceLogTop,
            13 => Self::SpruceLeaves,
            14 => Self::Sand,
            15 => Self::Gravel,
            16 => Self::Bedrock,
            17 => Self::OakLog,
            18 => Self::OakLeaves,
            19 => Self::OakLogTop,
            20 => Self::BirchLog,
            21 => Self::BirchLeaves,
            22 => Self::BirchLogTop,
            23 => Self::Water,
            24 => Self::Torch,
            25 => Self::CoalOre,
            26 => Self::IronOre,
            27 => Self::GoldOre,
            28 => Self::LapisOre,
            29 => Self::DiamondOre,
            _ => Self::Stone,
        }
    }
}

/// Opaque-class lookup by material id; class checks dominate AO sampling.
const IS_OPAQUE_ID: [bool; 256] = {
    let mut table = [false; 256];
    let mut index = 0;
    while index < Material::ALL.len() {
        let material = Material::ALL[index];
        table[material as u32 as usize] = material.class() as u32 == BlockClass::Opaque as u32;
        index += 1;
    }
    table
};

#[inline]
pub fn is_opaque_id(material: u8) -> bool {
    IS_OPAQUE_ID[material as usize]
}

// Layer order matches Material. Keep the supplied images intact: the GPU
// texture array selects a face without baking a new atlas or tinting dirt.
pub const TEXTURES: [&[u8]; 30] = [
    include_bytes!("../../res/blocks/grass_carried.png"),
    include_bytes!("../../res/blocks/grass_side_carried.png"),
    include_bytes!("../../res/blocks/dirt.png"),
    include_bytes!("../../res/blocks/stone.png"),
    include_bytes!("../../res/blocks/stone_andesite.png"),
    include_bytes!("../../res/blocks/snow.png"),
    include_bytes!("../../res/blocks/grass_side_snowed.png"),
    include_bytes!("../../res/blocks/double_plant_grass_carried.png"),
    include_bytes!("../../res/blocks/flower_dandelion.png"),
    include_bytes!("../../res/blocks/flower_oxeye_daisy.png"),
    include_bytes!("../../res/blocks/flower_cornflower.png"),
    include_bytes!("../../res/blocks/log_spruce.png"),
    include_bytes!("../../res/blocks/log_spruce_top.png"),
    include_bytes!("../../res/blocks/leaves_spruce_cutout.png"),
    include_bytes!("../../res/blocks/sand.png"),
    include_bytes!("../../res/blocks/gravel.png"),
    include_bytes!("../../res/blocks/bedrock.png"),
    include_bytes!("../../res/blocks/log_oak.png"),
    include_bytes!("../../res/blocks/leaves_oak_cutout.png"),
    include_bytes!("../../res/blocks/log_oak_top.png"),
    include_bytes!("../../res/blocks/log_birch.png"),
    include_bytes!("../../res/blocks/leaves_birch_cutout.png"),
    include_bytes!("../../res/blocks/log_birch_top.png"),
    include_bytes!("../../res/blocks/water.png"),
    include_bytes!("../../res/blocks/torch.png"),
    include_bytes!("../../res/blocks/coal_ore.png"),
    include_bytes!("../../res/blocks/iron_ore.png"),
    include_bytes!("../../res/blocks/gold_ore.png"),
    include_bytes!("../../res/blocks/lapis_ore.png"),
    include_bytes!("../../res/blocks/diamond_ore.png"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_material_has_a_class_and_texture_layer() {
        assert_eq!(TEXTURES.len(), Material::ALL.len());
        for material in Material::ALL {
            let _ = material.class();
        }
    }

    #[test]
    fn wind_and_alpha_test_match_the_legacy_rules() {
        for material in [
            Material::TallGrass,
            Material::Dandelion,
            Material::OxeyeDaisy,
            Material::Cornflower,
        ] {
            assert!(material.wind());
            assert!(material.alpha_test());
            assert_eq!(material.shadow_policy(), ShadowPolicy::None);
        }
        assert!(Material::SpruceLeaves.alpha_test());
        assert!(!Material::SpruceLeaves.wind());
        assert_eq!(
            Material::SpruceLeaves.shadow_policy(),
            ShadowPolicy::AlphaTested
        );
        assert!(!Material::Stone.alpha_test());
        assert!(!Material::Stone.wind());
        assert_eq!(Material::Stone.shadow_policy(), ShadowPolicy::Opaque);
    }

    #[test]
    fn from_round_trips_every_material() {
        for (index, material) in Material::ALL.iter().enumerate() {
            assert_eq!(Material::from(index as u32), *material);
        }
    }
}
