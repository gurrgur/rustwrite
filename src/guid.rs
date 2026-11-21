//! GUIDs are the Windows `GUID` layout, not the `uuid` crate's byte order.

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

impl Guid {
    pub const fn from_u128(v: u128) -> Self {
        Self {
            data1: (v >> 96) as u32,
            data2: (v >> 80) as u16,
            data3: (v >> 64) as u16,
            data4: [
                (v >> 56) as u8,
                (v >> 48) as u8,
                (v >> 40) as u8,
                (v >> 32) as u8,
                (v >> 24) as u8,
                (v >> 16) as u8,
                (v >> 8) as u8,
                v as u8,
            ],
        }
    }
}

pub const IID_IUNKNOWN: Guid = Guid::from_u128(0x00000000_0000_0000_c000_000000000046);
pub const IID_IDWRITE_FACTORY: Guid = Guid::from_u128(0xb859ee5a_d838_4b5b_a2e8_1adc7d93db48);
pub const IID_IDWRITE_FACTORY1: Guid = Guid::from_u128(0x30572f99_dac6_41db_a16e_0486307e606a);
pub const IID_IDWRITE_FACTORY2: Guid = Guid::from_u128(0x0439fc60_ca44_4994_8dee_3a9af7b732ec);
pub const IID_IDWRITE_FACTORY3: Guid = Guid::from_u128(0x9a1b41c3_d3bb_466a_87fc_fe67556a3b65);
pub const IID_IDWRITE_FACTORY4: Guid = Guid::from_u128(0x4b0b5bd3_0797_4549_8ac5_fe915cc53856);
pub const IID_IDWRITE_FACTORY5: Guid = Guid::from_u128(0x958db99a_be2a_4f09_af7d_65189803d1d3);
pub const IID_IDWRITE_FONT_FILE: Guid = Guid::from_u128(0x739d886a_cef5_47dc_8769_1a8b41bebbb0);
pub const IID_IDWRITE_FONT_FILE_LOADER: Guid = Guid::from_u128(0x727cad4e_d6af_4c9e_8a08_d695b11caa49);
pub const IID_IDWRITE_LOCAL_FONT_FILE_LOADER: Guid =
    Guid::from_u128(0xb2d9f3ec_c9fe_4a11_a2ec_d86208f7c0a2);
pub const IID_IDWRITE_FONT_FILE_STREAM: Guid = Guid::from_u128(0x6d4865fe_0ab8_4d91_8f62_5dd6be34a3e0);
pub const IID_IDWRITE_INMEMORY_FONT_FILE_LOADER: Guid = Guid::from_u128(0xdc102f47_a12d_4b1c_822d_9e117e33043f);
pub const IID_IDWRITE_FONT_FACE: Guid = Guid::from_u128(0x5f49804d_7024_4d43_bfa9_d25984f53849);
pub const IID_IDWRITE_FONT_FACE1: Guid = Guid::from_u128(0xa71efdb4_9fdb_4838_ad90_cfc3be8c3daf);
pub const IID_IDWRITE_FONT_FACE2: Guid = Guid::from_u128(0xd8b768ff_64bc_4e66_982b_ec8e87f693f7);
pub const IID_IDWRITE_FONT_FACE3: Guid = Guid::from_u128(0xd37d7598_09be_4222_a236_2081341cc1f2);
pub const IID_IDWRITE_FONT_FACE4: Guid = Guid::from_u128(0x27f2a904_4eb8_441d_9678_0563f53e3e2f);
pub const IID_IDWRITE_FONT_FACE5: Guid = Guid::from_u128(0x98eff3a5_b667_479a_b145_e2fa5b9fdc29);
pub const IID_IDWRITE_RENDERING_PARAMS: Guid =
    Guid::from_u128(0x2f0da53a_2add_47cd_82ee_d9ec34688e75);
pub const IID_IDWRITE_RENDERING_PARAMS1: Guid = Guid::from_u128(0x94413cf4_a6fc_4248_8b50_6674348fcad3);
pub const IID_IDWRITE_RENDERING_PARAMS2: Guid = Guid::from_u128(0xf9d711c3_9777_40ae_87e8_3e5af9bf0948);
pub const IID_IDWRITE_RENDERING_PARAMS3: Guid = Guid::from_u128(0xb7924baa_391b_412a_8c5c_e44cc2d867dc);
pub const IID_IDWRITE_GLYPH_RUN_ANALYSIS: Guid = Guid::from_u128(0x7d97dbf7_e085_42d4_81e3_6a883bded118);
pub const IID_IDWRITE_FONT_COLLECTION: Guid =
    Guid::from_u128(0xa84cee02_3eea_4eee_a827_87c1a02a0fcd);
pub const IID_IDWRITE_FONT_FAMILY: Guid = Guid::from_u128(0xda20d8ef_812a_4c43_9802_62ec4abd7add);
pub const IID_IDWRITE_FONT: Guid = Guid::from_u128(0xacd16696_8c5f_4d1d_877e_fe3f1d38f833);
pub const IID_IDWRITE_FONT_LIST: Guid = Guid::from_u128(0x1a0d8438_1d97_4ec1_aef9_a2fb86ed6acb);
pub const IID_IDWRITE_FONT_FALLBACK: Guid = Guid::from_u128(0xefa008f9_f7a1_48bf_b05c_f224713cc0ff);
pub const IID_IDWRITE_LOCALIZED_STRINGS: Guid = Guid::from_u128(0x08256209_099a_4b34_b86d_c22b110e7771);
pub const IID_IDWRITE_TEXT_FORMAT: Guid =
    Guid::from_u128(0x9c906818_31d7_4fd3_a151_7c5e225db55a);
pub const IID_IDWRITE_TEXT_LAYOUT: Guid =
    Guid::from_u128(0x53737037_6d14_410b_9b0b_3feeb1556d3b);
