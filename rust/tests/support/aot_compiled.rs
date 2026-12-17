// ASL functions compiled ahead of time (asl::aot::ForgeAOT); not edited by hand
#[allow(warnings, clippy::all)]
pub mod compiled {
use asl::forge::forge_compiled::{ForgeBody, ForgeCallee, ForgeCompiled, ForgeContext, ForgeInstruction};

/// Adds these functions to the ones the program has compiled: called once, before any script is made.
pub fn register() {
    ForgeCompiled::register(&FUNCTIONS);
}

static FUNCTIONS: [(u64, u64, ForgeBody); 123] = [
    (0x3AD3B30DF556B554, 0x4B0168CF4D26F43C, ForgeBody { entry: f1, direct: unsafe { std::mem::transmute(d1 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xD97DC727CE77F3E, 0x3939103822C0F6C9, ForgeBody { entry: f2, direct: unsafe { std::mem::transmute(d2 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xCB5E4A53C5BB87CE, 0x1DE54E9EB1E388C9, ForgeBody { entry: f3, direct: unsafe { std::mem::transmute(d3 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x4D0AC1FEA90883F2, 0x8CD525717486467D, ForgeBody { entry: f4, direct: unsafe { std::mem::transmute(d4 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x2475CEFABA95F9DE, 0xDDAD67ADFC17EB80, ForgeBody { entry: f5, direct: unsafe { std::mem::transmute(d5 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x8D1EE68F9347D931, 0xBD0032E105DABF0F, ForgeBody { entry: f6, direct: unsafe { std::mem::transmute(d6 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xF836C970A0AC4497, 0x128D61EABD515A2, ForgeBody { entry: f7, direct: unsafe { std::mem::transmute(d7 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xD8C7007D6F553F97, 0xE037145960FBB78A, ForgeBody { entry: f8, direct: unsafe { std::mem::transmute(d8 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xB829F77916ABCA50, 0xB5444BCD031412BC, ForgeBody { entry: f9, direct: unsafe { std::mem::transmute(d9 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xD8E993A49961453, 0x6614DB92D5470F49, ForgeBody { entry: f10, direct: unsafe { std::mem::transmute(d10 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x279A910B7EF6725D, 0xE69B96A314289CED, ForgeBody { entry: f11, direct: unsafe { std::mem::transmute(d11 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x6AE7CEB15E866624, 0xAB7FB3C5B5698F2E, ForgeBody { entry: f12, direct: unsafe { std::mem::transmute(d12 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x18B24DC3781F65DE, 0xE9E5B7D027E3ADD8, ForgeBody { entry: f13, direct: unsafe { std::mem::transmute(d13 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xB1F64C7731A09CA9, 0x9994C83D36C825AC, ForgeBody { entry: f14, direct: unsafe { std::mem::transmute(d14 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x7D3490F77BB0049B, 0x1B2E8B930CD85E7A, ForgeBody { entry: f15, direct: unsafe { std::mem::transmute(d15 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64) } }),
    (0x45474AC3CD2C82F8, 0x6FD91E173CD947F, ForgeBody { entry: f16, direct: unsafe { std::mem::transmute(d16 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x97E0418A01CC95D1, 0x6E1FC8F83EDBA496, ForgeBody { entry: f17, direct: unsafe { std::mem::transmute(d17 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64) } }),
    (0x215EF95CFFF0BADC, 0x22A6BED96C2A2B37, ForgeBody { entry: f18, direct: unsafe { std::mem::transmute(d18 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64) } }),
    (0xE2449DCF0C8C4590, 0xF310E4E4BC58C830, ForgeBody { entry: f19, direct: unsafe { std::mem::transmute(d19 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x13AC26321F7C5974, 0x3040E51CB34306D6, ForgeBody { entry: f20, direct: unsafe { std::mem::transmute(d20 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64) } }),
    (0x5CF6DD430DDBE325, 0xF34FD57F9BD6263D, ForgeBody { entry: f21, direct: unsafe { std::mem::transmute(d21 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xD4A1A70208EC7CED, 0x748546B1F617C4C5, ForgeBody { entry: f22, direct: unsafe { std::mem::transmute(d22 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xE7636E1F915BAE54, 0xED54A7E86AA50471, ForgeBody { entry: f23, direct: unsafe { std::mem::transmute(d23 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x89DB5EDEDEAEBE5F, 0x89D6BDBE260867AA, ForgeBody { entry: f24, direct: unsafe { std::mem::transmute(d24 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x99055358A203DD67, 0x7344E4609C4F74BE, ForgeBody { entry: f25, direct: unsafe { std::mem::transmute(d25 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xA2FA0AD01FAD0664, 0xAA779E4674E2AC62, ForgeBody { entry: f26, direct: unsafe { std::mem::transmute(d26 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x7574DFE26446180, 0xCC10E54C6560A247, ForgeBody { entry: f27, direct: unsafe { std::mem::transmute(d27 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x1DD5D4D3B8011AA6, 0x409DFFE8489FEEBE, ForgeBody { entry: f28, direct: unsafe { std::mem::transmute(d28 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x597FC7629BAD81FE, 0x1DD7A828492789B6, ForgeBody { entry: f29, direct: unsafe { std::mem::transmute(d29 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x5604D87978D7C48C, 0x218D57B6B96CA8A1, ForgeBody { entry: f30, direct: unsafe { std::mem::transmute(d30 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xF6FE678ED31EEE63, 0x9B66D5698E0D172D, ForgeBody { entry: f31, direct: unsafe { std::mem::transmute(d31 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x90C02B34CF06FF0E, 0xBE79AE7584F75B9E, ForgeBody { entry: f32, direct: unsafe { std::mem::transmute(d32 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x9FCCB3D802A14F0D, 0xF6A393861720B79E, ForgeBody { entry: f33, direct: unsafe { std::mem::transmute(d33 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x3FB925668A19E892, 0xF3423DB1503DD4F1, ForgeBody { entry: f34, direct: unsafe { std::mem::transmute(d34 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xFA9E192EA16EDCA0, 0x37ACEBD4821D126A, ForgeBody { entry: f35, direct: unsafe { std::mem::transmute(d35 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x92383E424E625FF2, 0x35338CD62CD2A113, ForgeBody { entry: f36, direct: unsafe { std::mem::transmute(d36 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64) } }),
    (0xD906AD3520135E64, 0xFACB3D9ADE2CA715, ForgeBody { entry: f37, direct: unsafe { std::mem::transmute(d37 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x583A59CFDC035E91, 0x9C56356E04D49A63, ForgeBody { entry: f38, direct: unsafe { std::mem::transmute(d38 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x866BCC965365AF39, 0xC91B0482DA84E0E, ForgeBody { entry: f39, direct: unsafe { std::mem::transmute(d39 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xE416958F5473B760, 0x2A010DD4FB7164F1, ForgeBody { entry: f40, direct: unsafe { std::mem::transmute(d40 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x21EC8B13BDF3553E, 0x3A5202EC26B2AB86, ForgeBody { entry: f41, direct: unsafe { std::mem::transmute(d41 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xCBF4C0B606C7DD7D, 0x7C0258CB0871145C, ForgeBody { entry: f42, direct: unsafe { std::mem::transmute(d42 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x9FDAEC32D2C971EA, 0x1E0E1E4B98795EE7, ForgeBody { entry: f43, direct: unsafe { std::mem::transmute(d43 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x992B109B6AFE7368, 0x2772D0F56CC4CBE, ForgeBody { entry: f44, direct: unsafe { std::mem::transmute(d44 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64, i64) -> i64) } }),
    (0xD26B392417B3AF63, 0xB267383141BCA261, ForgeBody { entry: f45, direct: unsafe { std::mem::transmute(d45 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x1F3A1D49B9759CDA, 0xB6A221D7E82E615E, ForgeBody { entry: f46, direct: unsafe { std::mem::transmute(d46 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64, i64) -> i64) } }),
    (0x3E4F45246D3A718F, 0x57F883E77629B20C, ForgeBody { entry: f47, direct: unsafe { std::mem::transmute(d47 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xFCD557047B8BB55C, 0xAA2F3D21C7EA2F2E, ForgeBody { entry: f48, direct: unsafe { std::mem::transmute(d48 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xC623F46F8C78DEEE, 0xF3E450905D8544B8, ForgeBody { entry: f49, direct: unsafe { std::mem::transmute(d49 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x6826E47232C90D84, 0x58E45182181F19F4, ForgeBody { entry: f50, direct: unsafe { std::mem::transmute(d50 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x824EDFCA767CB0E0, 0x8B02D4F134FC5A07, ForgeBody { entry: f51, direct: unsafe { std::mem::transmute(d51 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x7F270979898D245A, 0x56E85FA0870F9506, ForgeBody { entry: f52, direct: unsafe { std::mem::transmute(d52 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x8F71ECB05BEC738, 0xD5C06304E62B1040, ForgeBody { entry: f53, direct: unsafe { std::mem::transmute(d53 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xA7169B8AEB0540B0, 0xC2BBAE07CC68758, ForgeBody { entry: f54, direct: unsafe { std::mem::transmute(d54 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x69A88FC0D019795D, 0x2DFB1CDE7030726, ForgeBody { entry: f55, direct: unsafe { std::mem::transmute(d55 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x694CD0C511568268, 0xD393E07EB65AD3DE, ForgeBody { entry: f56, direct: unsafe { std::mem::transmute(d56 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xC3DC963C96ADBF06, 0x4A7EDD53394F810A, ForgeBody { entry: f57, direct: unsafe { std::mem::transmute(d57 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xCBF09D2E85ACE9D6, 0x6D5755AE39BBF937, ForgeBody { entry: f58, direct: unsafe { std::mem::transmute(d58 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x5372917609F958E4, 0xA550964E9A602EE7, ForgeBody { entry: f59, direct: unsafe { std::mem::transmute(d59 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x8ACF5CF25FBD3E36, 0x638D3BD76087FE71, ForgeBody { entry: f60, direct: unsafe { std::mem::transmute(d60 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xE736C1130F41E84B, 0xDAC5632BCF52F42, ForgeBody { entry: f61, direct: unsafe { std::mem::transmute(d61 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64) } }),
    (0xA5BAE01DA3A28630, 0x12CB6CBCD4807395, ForgeBody { entry: f62, direct: unsafe { std::mem::transmute(d62 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x2F124950F12D119A, 0x39471D73B73BD9B3, ForgeBody { entry: f63, direct: unsafe { std::mem::transmute(d63 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64) } }),
    (0x9900F41A705FBA0C, 0xC7D0F642632224AC, ForgeBody { entry: f64, direct: unsafe { std::mem::transmute(d64 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x85CC8079D4E1E94C, 0x2FE1B4E7FADA1846, ForgeBody { entry: f65, direct: unsafe { std::mem::transmute(d65 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xFC852BECA9B5BC2E, 0x85E9922E4F420A8F, ForgeBody { entry: f66, direct: unsafe { std::mem::transmute(d66 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xB709370B30CC8121, 0x74C9173D9E87A490, ForgeBody { entry: f67, direct: unsafe { std::mem::transmute(d67 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64, i64) -> i64) } }),
    (0x72EEEBD11E5C4EA, 0xA3D323D2CF3B6CF4, ForgeBody { entry: f68, direct: unsafe { std::mem::transmute(d68 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x746AE2A6D485F2D0, 0xFB2803AF2BB4AE6C, ForgeBody { entry: f69, direct: unsafe { std::mem::transmute(d69 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x5F115FEFF1B33BAA, 0x2170AA170D4DC2F9, ForgeBody { entry: f70, direct: unsafe { std::mem::transmute(d70 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x21A4758E39B9447B, 0xF5149159F7D2A99A, ForgeBody { entry: f71, direct: unsafe { std::mem::transmute(d71 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x195E0F36E7182273, 0xE4254F01FF056E49, ForgeBody { entry: f72, direct: unsafe { std::mem::transmute(d72 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64) } }),
    (0x661B12123245DFE0, 0xE7F14EC4F6FE8618, ForgeBody { entry: f73, direct: unsafe { std::mem::transmute(d73 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xCDA40BD7940B0175, 0x1037F1155E88E773, ForgeBody { entry: f74, direct: unsafe { std::mem::transmute(d74 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xE20BA910C83CF4EC, 0xA90DABBBFBABE345, ForgeBody { entry: f75, direct: unsafe { std::mem::transmute(d75 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x84953717DD0BCCF1, 0xA833536B426E6DB0, ForgeBody { entry: f76, direct: unsafe { std::mem::transmute(d76 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x986CB63608B12B13, 0xCE5A55219F2BD208, ForgeBody { entry: f77, direct: unsafe { std::mem::transmute(d77 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x681E9B48526E9BAF, 0xC3D77B6C4DCDA6D3, ForgeBody { entry: f78, direct: unsafe { std::mem::transmute(d78 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x4D7EEAE82E495B4E, 0x361964E761B9C3A3, ForgeBody { entry: f79, direct: unsafe { std::mem::transmute(d79 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x196B8073777FF5C9, 0x661194251E7B7D01, ForgeBody { entry: f80, direct: unsafe { std::mem::transmute(d80 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64) } }),
    (0x2329C41C51D44338, 0x2FEE51D6EC82EA24, ForgeBody { entry: f81, direct: unsafe { std::mem::transmute(d81 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64, i64) -> i64) } }),
    (0x4CC5552560612201, 0x70541E614D6A17B4, ForgeBody { entry: f82, direct: unsafe { std::mem::transmute(d82 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x15DFB0805821DA5C, 0xB96531E2774DF65A, ForgeBody { entry: f83, direct: unsafe { std::mem::transmute(d83 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xA83E45499BDA8181, 0x78A5D748E47F58E7, ForgeBody { entry: f84, direct: unsafe { std::mem::transmute(d84 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xC9DAB513E3783761, 0x46B8EAFD7E7E1170, ForgeBody { entry: f85, direct: unsafe { std::mem::transmute(d85 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64, i64) -> i64) } }),
    (0x82313C3E65D95903, 0x6867F99B4B1A22B6, ForgeBody { entry: f86, direct: unsafe { std::mem::transmute(d86 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64, i64) -> i64) } }),
    (0x8C2A70E367ABD53B, 0xEF83DD586715EA67, ForgeBody { entry: f87, direct: unsafe { std::mem::transmute(d87 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xA9F0AC1F013C432A, 0xA49FAAF189490070, ForgeBody { entry: f88, direct: unsafe { std::mem::transmute(d88 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xDF9705CA64E24680, 0x6EB3649717087104, ForgeBody { entry: f89, direct: unsafe { std::mem::transmute(d89 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xB64FFE217D5FD4A0, 0xC712384683B45F34, ForgeBody { entry: f90, direct: unsafe { std::mem::transmute(d90 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xD89D9A6B17A3DBE0, 0xCC5DBEA757F8138, ForgeBody { entry: f91, direct: unsafe { std::mem::transmute(d91 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x2E6485FE01D7F299, 0xBCF853BACC2728AC, ForgeBody { entry: f92, direct: unsafe { std::mem::transmute(d92 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xD66D152E355AE3B1, 0xA788A81DAB45D3F4, ForgeBody { entry: f93, direct: unsafe { std::mem::transmute(d93 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x8C1B4F31ED1DA8E2, 0xE2DC7C7FD38978D5, ForgeBody { entry: f94, direct: unsafe { std::mem::transmute(d94 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) -> i64) } }),
    (0x89B0F0DCDF1F0CC4, 0xCA21ACE7531F7ABB, ForgeBody { entry: f95, direct: unsafe { std::mem::transmute(d95 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x266D77E2017BD5C3, 0xA64F6F9F5CCD86CA, ForgeBody { entry: f96, direct: unsafe { std::mem::transmute(d96 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xE6A5A34F8A45ECD8, 0x56D1F0B7BC4D105C, ForgeBody { entry: f97, direct: unsafe { std::mem::transmute(d97 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xD7AC3D027EA095B8, 0x7245E66DADD4906C, ForgeBody { entry: f98, direct: unsafe { std::mem::transmute(d98 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x119D2939FB633823, 0xBDFD711ECE80FE07, ForgeBody { entry: f99, direct: unsafe { std::mem::transmute(d99 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xF55035C93CF24DCF, 0xFE6F728856193336, ForgeBody { entry: f100, direct: unsafe { std::mem::transmute(d100 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x848CF7CD16E2B0DF, 0xC874B0968974FCE5, ForgeBody { entry: f101, direct: unsafe { std::mem::transmute(d101 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x473C804FB3A0520D, 0xB128F8851C97DBF8, ForgeBody { entry: f102, direct: unsafe { std::mem::transmute(d102 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x88F4E5ED23792E96, 0xF986CCCA08FA0240, ForgeBody { entry: f103, direct: unsafe { std::mem::transmute(d103 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x19CCD43D3A59F55F, 0xC96FE5D44707ACCA, ForgeBody { entry: f104, direct: unsafe { std::mem::transmute(d104 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xA2858C7862E4640F, 0x688DB16E7B82F8B6, ForgeBody { entry: f105, direct: unsafe { std::mem::transmute(d105 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x9AA4DCC0CFD15C76, 0xEFFF32E0FA96DFB3, ForgeBody { entry: f106, direct: unsafe { std::mem::transmute(d106 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x6C66A0E685626258, 0xB819C54B28E62F5C, ForgeBody { entry: f107, direct: unsafe { std::mem::transmute(d107 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xF9191D8AA5156533, 0x37E554A44AAD8DA3, ForgeBody { entry: f108, direct: unsafe { std::mem::transmute(d108 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x42979FB25023985B, 0x61B60EBDBBB2F43, ForgeBody { entry: f109, direct: unsafe { std::mem::transmute(d109 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xBB66912E1C3ADE8, 0x839FB3AF49A404B4, ForgeBody { entry: f110, direct: unsafe { std::mem::transmute(d110 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x81C44A0268ED605E, 0x50F4C3E395C52582, ForgeBody { entry: f111, direct: unsafe { std::mem::transmute(d111 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0x2184932A1A49674A, 0x79176AB6105421F8, ForgeBody { entry: f112, direct: unsafe { std::mem::transmute(d112 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64) } }),
    (0xF8372328CB23A099, 0xB4D55EC339A0BB82, ForgeBody { entry: f113, direct: unsafe { std::mem::transmute(d113 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64) } }),
    (0x78B439F7601CDEB5, 0x7D0BC5FBE0BDF34B, ForgeBody { entry: f114, direct: unsafe { std::mem::transmute(d114 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x20815BE31BBC1D7E, 0x869ED7CA4D11635E, ForgeBody { entry: f115, direct: unsafe { std::mem::transmute(d115 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x3382FA1BE79F815F, 0x82039838BE6BD914, ForgeBody { entry: f116, direct: unsafe { std::mem::transmute(d116 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x21A08A1D4806C77B, 0xE3092FF64243799F, ForgeBody { entry: f117, direct: unsafe { std::mem::transmute(d117 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x93C55EF9121E8B72, 0x7B0D8EBCC0F5ED4A, ForgeBody { entry: f118, direct: unsafe { std::mem::transmute(d118 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0x5F8CC31F65D7E8D0, 0xF249D69C6733A22B, ForgeBody { entry: f119, direct: unsafe { std::mem::transmute(d119 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xAF66673349565FCB, 0x94E25BBA1635BB3A, ForgeBody { entry: f120, direct: unsafe { std::mem::transmute(d120 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64) } }),
    (0xE69C45D3A7D21AAF, 0x91B28B75772CDFD5, ForgeBody { entry: f121, direct: unsafe { std::mem::transmute(d121 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64) } }),
    (0x31C693B3DEEBE1A3, 0x7ED33585EEF5BB5, ForgeBody { entry: f122, direct: unsafe { std::mem::transmute(d122 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64) } }),
    (0xB59F408ABE6D4DFD, 0xA409FA27A363B092, ForgeBody { entry: f123, direct: unsafe { std::mem::transmute(d123 as unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64) } }),
];

unsafe fn f1(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d1(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d1(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 17) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
*f.add(7) = 0;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 19, 0, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut u64).add(3) as i64);
if !(w11 == 0i64) { break 'b1; }
w7 = ForgeCompiled::allocate(f, 3, (*c.add(2)).d);
w8 = (*ForgeCompiled::constants(t).add(0) as i64);
if w7 == 0 { *f.add(7) = (w7 as u64); *f.add(8) = (w8 as u64); ForgeCompiled::fault(c, 19, 4, f); return ForgeCompiled::out(x, f); }
*(w7 as *mut u64).add(1) = w8 as u64;
*f.add(7) = (w7 as u64); ForgeCompiled::fault(c, 19, 5, f);
return ForgeCompiled::out(x, f);
}
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 19, 6, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(1) as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 19, 7, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut u64).add(2) as i64);
{ let a = w9 as *mut u64; let at = w11;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(9) = (w9 as u64); *f.add(11) = (w11 as u64); ForgeCompiled::fault(c, 19, 8, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
w6 = (*(a.add(2) as *mut i64).add(at) as i64);
}
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 19, 9, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut u64).add(2) as i64);
w12 = (w11.wrapping_add(1i64) as i32 as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 19, 11, f); return ForgeCompiled::out(x, f); }
w10 = (*(w5 as *mut u64).add(1) as i64);
if w10 == 0 { *f.add(10) = (w10 as u64); ForgeCompiled::fault(c, 19, 12, f); return ForgeCompiled::out(x, f); }
w11 = (*(w10 as *mut i64).add(1));
if w11 == 0 { *f.add(11) = (w11 as u64); *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 19, 13, f); return ForgeCompiled::out(x, f); }
w13 = (w12.wrapping_rem(w11) as i32 as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(13) = (w13 as u64); ForgeCompiled::fault(c, 19, 14, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = (w13 as i32 as i64) as u64;
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 19, 15, f); return ForgeCompiled::out(x, f); }
w13 = (*(w5 as *mut u64).add(3) as i64);
w12 = (w13.wrapping_sub(1i64) as i32 as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 19, 17, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(3) = (w12 as i32 as i64) as u64;
return w6;
}

unsafe fn f2(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d2(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d2(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 19) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
*f.add(7) = 0;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
*f.add(11) = 0;
*f.add(12) = 0;
*f.add(13) = 0;
*f.add(14) = 0;
*f.add(15) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;
let mut w15: i64 = 0;
'b1: {
if ForgeCompiled::overrides(c.add(0), w5) {

{ let n = ForgeCompiled::step(c, 14, 0, f);
if n == c.add(2) {
w7 = (*f.add(7) as i64);
break 'b1; }
if n != c.add(1) { return ForgeCompiled::out(x, f); } }
}

if ForgeCompiled::step(c, 14, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);

}
'b2: {
if w7 == 0 { *f.add(7) = (w7 as u64); ForgeCompiled::fault(c, 14, 2, f); return ForgeCompiled::out(x, f); }
w8 = (*(w7 as *mut u64).add(1) as i64);
w9 = (*ForgeCompiled::constants(t).add(0) as i64);
*f.add(8) = (w8 as u64); *f.add(9) = (w9 as u64); 
if ForgeCompiled::step(c, 14, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
w10 = (*f.add(10) as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 14, 5, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut u64).add(1) as i64);
*f.add(11) = (w11 as u64); 
if ForgeCompiled::step(c, 14, 6, f) != c.add(7) { return ForgeCompiled::out(x, f); }
w6 = (*f.add(6) as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 14, 7, f); return ForgeCompiled::out(x, f); }
w12 = (*(w5 as *mut u64).add(2) as i64); *f.add(12) = w12 as u64;
if !(w12 != 0i64) { break 'b2; }
w13 = (*ForgeCompiled::constants(t).add(1) as i64);
*f.add(13) = (w13 as u64); 
if ForgeCompiled::step(c, 14, 10, f) != c.add(11) { return ForgeCompiled::out(x, f); }
w14 = (*f.add(14) as i64);
{ let u = ForgeCompiled::target(c.add(11), w12 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(19), w12); if ForgeCompiled::threw(x) { return 0; }
w15 = ((r as u64) as i64);
} else {
*f.add(12) = (w12 as u64); if ForgeCompiled::call(c, 14, 11, f) != c.add(12) { return ForgeCompiled::out(x, f); }
w15 = (*f.add(15) as i64);
} }
*f.add(15) = (w15 as u64); 
if ForgeCompiled::step(c, 14, 12, f) != c.add(13) { return ForgeCompiled::out(x, f); }
w6 = (*f.add(6) as i64);

}
return w6;
}

unsafe fn f3(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d3(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d3(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 11) { return 0; }
*f.add(5) = a5 as u64;
*f.add(8) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
{ let u = ForgeCompiled::target(c.add(0), w5 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(11), w5); if ForgeCompiled::threw(x) { return 0; }
w8 = ((r as u64) as i64);
} else {
*f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 3, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w8 = (*f.add(8) as i64);
} }
*f.add(8) = (w8 as u64); *f.add(9) = (3i64 as u64); 
if ForgeCompiled::step(c, 3, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
return 0;
}

unsafe fn f4(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d4(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d4(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 10) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
if (4i64 as u64) > i32::MAX as u64 { *f.add(7) = (4i64 as u64); ForgeCompiled::fault(c, 4, 0, f); return ForgeCompiled::out(x, f); }
w6 = ForgeCompiled::allocate_array(f, 4i64, 8, (*c.add(0)).d);
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 4, 1, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = w6 as u64;
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(8) = (0i64 as u64); ForgeCompiled::fault(c, 4, 2, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = (0i64 as i32 as i64) as u64;
return 0;
}

unsafe fn f5(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d5(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d5(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 9) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
w6 = ForgeCompiled::allocate(f, 3, (*c.add(0)).d);
if w6 == 0 { *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 4, 1, f); return ForgeCompiled::out(x, f); }
*(w6 as *mut u64).add(1) = w5 as u64;
if w6 == 0 { *f.add(6) = (w6 as u64); *f.add(7) = ((-1i64) as u64); ForgeCompiled::fault(c, 4, 2, f); return ForgeCompiled::out(x, f); }
*(w6 as *mut u64).add(2) = ((-1i64) as i32 as i64) as u64;
return w6;
}

unsafe fn f6(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d6(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d6(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 2, 0, f); return ForgeCompiled::out(x, f); }
w6 = (*(w5 as *mut u64).add(2) as i64);
return w6;
}

unsafe fn f7(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d7(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d7(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 2, 0, f); return ForgeCompiled::out(x, f); }
w6 = (*(w5 as *mut u64).add(3) as i64);
return w6;
}

unsafe fn f8(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d8(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d8(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 8, 0, f); return ForgeCompiled::out(x, f); }
w7 = (*(w5 as *mut u64).add(2) as i64);
w8 = (w7.wrapping_add(1i64) as i32 as i64);
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(8) = (w8 as u64); ForgeCompiled::fault(c, 8, 2, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = (w8 as i32 as i64) as u64;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 8, 3, f); return ForgeCompiled::out(x, f); }
w8 = (*(w5 as *mut u64).add(2) as i64);
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 8, 4, f); return ForgeCompiled::out(x, f); }
w6 = (*(w5 as *mut u64).add(1) as i64);
{ let u = ForgeCompiled::target(c.add(5), w6 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, w6); if ForgeCompiled::threw(x) { return 0; }
w7 = ((r as u64) as i64);
} else {
ForgeCompiled::frame(x, t, f); *f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 8, 5, f) != c.add(6) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);
} }
w9 = ((w8 < w7) as i64);
return w9;
}

unsafe fn f9(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d9(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d9(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 4, 0, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = w6 as u64;
w9 = 0i64;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(9) = (w9 as u64); ForgeCompiled::fault(c, 4, 2, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = w9 as u64;
return 0;
}

unsafe fn f10(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d10(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d10(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
{ let u = ForgeCompiled::callee(c.add(0)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d9 as *const () { let r = d9(x, u, f, w5, w6); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f, w5, w6); if ForgeCompiled::threw(x) { return 0; } r };
} else {
ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 2, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f11(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d11(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d11(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 14) { return 0; }
*f.add(7) = 0;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
w7 = ForgeCompiled::allocate(f, 3, (*c.add(0)).d); *f.add(7) = w7 as u64;
w8 = (*ForgeCompiled::constants(t).add(0) as i64);
w9 = (*ForgeCompiled::constants(t).add(1) as i64);
*f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); *f.add(8) = (w8 as u64); *f.add(9) = (w9 as u64); 
if ForgeCompiled::step(c, 6, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
w10 = (*f.add(10) as i64);
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d10 as *const () { let r = d10(x, u, f.add(14), w7, w10); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(14), w7, w10); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(7) = (w7 as u64); *f.add(10) = (w10 as u64); if ForgeCompiled::call(c, 6, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
} }
*f.add(7) = (w7 as u64); ForgeCompiled::fault(c, 6, 5, f);
return ForgeCompiled::out(x, f);
}

unsafe fn f12(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d12(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d12(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 11) { return 0; }
*f.add(5) = a5 as u64;
*f.add(7) = 0;
*f.add(8) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
'b2: {
'b1: {
if w6 < 0i64 { break 'b1; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 8, 1, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(2) as i64);
if !(w6 >= w9) { break 'b2; }

}
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 8, 3, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(2) as i64);
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d11 as *const () { let r = d11(x, u, f.add(11), w6, w9); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(11), w6, w9); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(6) = (w6 as u64); *f.add(9) = (w9 as u64); if ForgeCompiled::call(c, 8, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
} }

}
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 8, 5, f); return ForgeCompiled::out(x, f); }
w7 = (*(w5 as *mut u64).add(1) as i64);
{ let a = w7 as *mut u64; let at = w6;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(6) = (w6 as u64); *f.add(7) = (w7 as u64); ForgeCompiled::fault(c, 8, 6, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
w8 = (*(a.add(2) as *mut i64).add(at) as i64);
}
return w8;
}

unsafe fn f13(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d13(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d13(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 4, 0, f); return ForgeCompiled::out(x, f); }
w6 = (*(w5 as *mut u64).add(1) as i64);
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 4, 1, f); return ForgeCompiled::out(x, f); }
w8 = (*(w5 as *mut u64).add(2) as i64);
{ let u = ForgeCompiled::target(c.add(2), w6 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f, w6, w8); if ForgeCompiled::threw(x) { return 0; }
w7 = ((r as u64) as i64);
} else {
ForgeCompiled::frame(x, t, f); *f.add(6) = (w6 as u64); *f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 4, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);
} }
return w7;
}

unsafe fn f14(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d14(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d14(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 14) { return 0; }
*f.add(5) = a5 as u64;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
'b1: {
w8 = (*ForgeCompiled::constants(t).add(0) as i64); *f.add(8) = w8 as u64;
if ForgeCompiled::overrides(c.add(1), w5) {

{ let n = ForgeCompiled::step(c, 6, 1, f);
if n == c.add(3) {
w9 = (*f.add(9) as i64);
break 'b1; }
if n != c.add(2) { return ForgeCompiled::out(x, f); } }
}

if ForgeCompiled::step(c, 6, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w9 = (*f.add(9) as i64);

}
*f.add(9) = (w9 as u64); 
if ForgeCompiled::step(c, 6, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
w10 = (*f.add(10) as i64);
*f.add(12) = (3i64 as u64); 
if ForgeCompiled::step(c, 6, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
return 0;
}

unsafe fn f15(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d15(x, *f.add(3) as *mut ForgeCallee, f));
}
unsafe fn d15(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = 0;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w14: i64 = 0;
let mut w15: i64 = 0;
let mut w16: i64 = 0;
let mut w17: i64 = 0;
let mut w18: i64 = 0;
let mut w19: i64 = 0;
let mut w20: i64 = 0;
let mut w21: i64 = 0;
'b1: {
w21 = (*((*c.add(0)).table as *mut u64) as i64);
if !(w21 != 0) { break 'b1; }
return 0;
}
if !ForgeCompiled::enter(x, t, f, 26) { return 0; }
*f.add(5) = 0;
*f.add(6) = 0;
*f.add(7) = 0;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
*f.add(11) = 0;
*f.add(12) = 0;
*f.add(14) = 0;
*f.add(15) = 0;
*f.add(16) = 0;
*f.add(17) = 0;
*f.add(18) = 0;
*f.add(19) = 0;
*f.add(20) = 0;
*((*c.add(3)).table as *mut u64) = (1i64 as u8 as i64) as u64;

'b9: {
'b7: {
'b6: {
'b5: {
'b3: {
'l2: loop {
'b4: {
w11 = (*((*c.add(4)).table as *mut u64) as i64);
if w11 == 0 { *f.add(11) = (w11 as u64); ForgeCompiled::fault(c, 43, 5, f); return ForgeCompiled::out(x, f); }
w21 = (*(w11 as *mut u64).add(3) as i64);
if !(w21 > 0i64) { break 'b3; }
{ let u = ForgeCompiled::callee(c.add(7)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d1 as *const () { let r = d1(x, u, f.add(26), w11); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(26), w11); if ForgeCompiled::threw(x) { return 0; } r };
w5 = ((r as u64) as i64);
} else {
*f.add(11) = (w11 as u64); if ForgeCompiled::call(c, 43, 7, f) != c.add(8) { return ForgeCompiled::out(x, f); }
w5 = (*f.add(5) as i64);
} }
{ let u = ForgeCompiled::delegated(w5 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if *(w5 as *mut i64).add(1) != 0 { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(26), *(w5 as *mut i64).add(1)) } else { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64>(p)(x, u, f.add(26)) }; if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b4; }
} else {
*f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 43, 8, f) != c.add(9) { break 'b4; }
} }
ForgeCompiled::tick(x, t);
continue 'l2;
}
w12 = (*f.add(4) as i64); *f.add(12) = w12 as u64;

if ForgeCompiled::step(c, 43, 15, f) != c.add(16) { return ForgeCompiled::out(x, f); }
w21 = (*f.add(21) as i64);
if !(w21 != 0) { break 'b5; }
w6 = w12;
{ let u = ForgeCompiled::callee(c.add(18)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d3 as *const () { let r = d3(x, u, f.add(26), w6); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(26), w6); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 43, 18, f) != c.add(19) { return ForgeCompiled::out(x, f); }
} }
ForgeCompiled::tick(x, t);
continue 'l2;
}
}
*((*c.add(10)).table as *mut u64) = (0i64 as u8 as i64) as u64;
w14 = (*((*c.add(11)).table as *mut u64) as i64);
if w14 == 0 { *f.add(14) = (w14 as u64); ForgeCompiled::fault(c, 43, 12, f); return ForgeCompiled::out(x, f); }
w21 = (*(w14 as *mut u64).add(2) as i64);
if w21 > 0i64 { break 'b6; }
break 'b7;
}
ForgeCompiled::fault(c, 43, 20, f);
return ForgeCompiled::out(x, f);
}
w7 = (*((*c.add(21)).table as *mut u64) as i64); *f.add(7) = w7 as u64;
w15 = ForgeCompiled::allocate(f, 3, (*c.add(22)).d); *f.add(15) = w15 as u64;
{ let u = ForgeCompiled::callee(c.add(23)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d4 as *const () { let r = d4(x, u, f.add(26), w15); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(26), w15); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(15) = (w15 as u64); if ForgeCompiled::call(c, 43, 23, f) != c.add(24) { return ForgeCompiled::out(x, f); }
} }
*((*c.add(24)).table as *mut u64) = w15 as u64;
{ let u = ForgeCompiled::callee(c.add(25)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d5 as *const () { let r = d5(x, u, f.add(26), w7); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(26), w7); if ForgeCompiled::threw(x) { return 0; } r };
w8 = ((r as u64) as i64); *f.add(8) = w8 as u64;
} else {
*f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 43, 25, f) != c.add(26) { return ForgeCompiled::out(x, f); }
w8 = (*f.add(8) as i64);
} }

'l8: loop {
'b10: {
{ let u = ForgeCompiled::target(c.add(28), w8 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(26), w8); if ForgeCompiled::threw(x) { return 0; }
w21 = ((r as u64) as i64);
} else {
*f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 43, 28, f) != c.add(29) { return ForgeCompiled::out(x, f); }
w21 = (*f.add(21) as i64);
} }
ForgeCompiled::tick(x, t);
if !(w21 != 0) { break 'b7; }
{ let u = ForgeCompiled::target(c.add(30), w8 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(26), w8); if ForgeCompiled::threw(x) { return 0; }
w9 = ((r as u64) as i64);
} else {
*f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 43, 30, f) != c.add(31) { return ForgeCompiled::out(x, f); }
w9 = (*f.add(9) as i64);
} }
{ let u = ForgeCompiled::delegated(w9 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if *(w9 as *mut i64).add(1) != 0 { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(26), *(w9 as *mut i64).add(1)) } else { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64>(p)(x, u, f.add(26)) }; if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; }
w10 = ((r as u64) as i64);
} else {
*f.add(9) = (w9 as u64); if ForgeCompiled::call(c, 43, 31, f) != c.add(32) { break 'b9; }
w10 = (*f.add(10) as i64);
} }
ForgeCompiled::tick(x, t);
if w10 != 0i64 { break 'b10; }
continue 'l8;
}
w16 = (*ForgeCompiled::constants(t).add(2) as i64); *f.add(16) = w16 as u64;
{ let u = ForgeCompiled::target(c.add(37), w10 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(26), w10); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; }
w17 = ((r as u64) as i64);
} else {
*f.add(10) = (w10 as u64); if ForgeCompiled::call(c, 43, 37, f) != c.add(38) { break 'b9; }
w17 = (*f.add(17) as i64);
} }
*f.add(17) = (w17 as u64); 
if ForgeCompiled::step(c, 43, 38, f) != c.add(39) { break 'b9; }
w18 = (*f.add(18) as i64);
{ let u = ForgeCompiled::callee(c.add(39)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d14 as *const () { let r = d14(x, u, f.add(26), w18); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(26), w18); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; } r };
} else {
*f.add(18) = (w18 as u64); if ForgeCompiled::call(c, 43, 39, f) != c.add(40) { break 'b9; }
} }
ForgeCompiled::tick(x, t);
continue 'l8;
}
}
return 0;
}
'b12: {
'b11: {
w19 = (*f.add(4) as i64);

if ForgeCompiled::step(c, 43, 34, f) != c.add(35) { break 'b11; }
break 'b12;
}
w20 = (*f.add(4) as i64);

}
ForgeCompiled::fault(c, 43, 42, f);
return ForgeCompiled::out(x, f);
}

unsafe fn f16(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d16(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d16(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
let mut w22: i64 = 0;
let mut w23: i64 = 0;
let mut w24: i64 = 0;
let mut w25: i64 = 0;
let mut w26: i64 = 0;
let mut w27: i64 = 0;
let mut w28: i64 = 0;
let mut w29: i64 = 0;
let mut w30: i64 = 0;
'b1: {
w22 = (*ForgeCompiled::constants(t).add(0) as i64);
w30 = ((w5 == w22) as i64);
w13 = (w30 as u8 as i64);
if w30 != 0 { break 'b1; }
w23 = (*ForgeCompiled::constants(t).add(1) as i64);
w13 = ((w5 == w23) as i64);

}
'b2: {
w30 = w13;
w12 = (w30 as u8 as i64);
if w30 != 0 { break 'b2; }
w24 = (*ForgeCompiled::constants(t).add(2) as i64);
w12 = ((w5 == w24) as i64);

}
'b3: {
w30 = w12;
w11 = (w30 as u8 as i64);
if w30 != 0 { break 'b3; }
w25 = (*ForgeCompiled::constants(t).add(3) as i64);
w11 = ((w5 == w25) as i64);

}
'b4: {
w30 = w11;
w10 = (w30 as u8 as i64);
if w30 != 0 { break 'b4; }
w26 = (*ForgeCompiled::constants(t).add(4) as i64);
w10 = ((w5 == w26) as i64);

}
'b5: {
w30 = w10;
w9 = (w30 as u8 as i64);
if w30 != 0 { break 'b5; }
w27 = (*ForgeCompiled::constants(t).add(5) as i64);
w9 = ((w5 == w27) as i64);

}
'b6: {
w30 = w9;
w8 = (w30 as u8 as i64);
if w30 != 0 { break 'b6; }
w28 = (*ForgeCompiled::constants(t).add(6) as i64);
w8 = ((w5 == w28) as i64);

}
'b7: {
w30 = w8;
w7 = (w30 as u8 as i64);
if w30 != 0 { break 'b7; }
w29 = (*ForgeCompiled::constants(t).add(7) as i64);
w7 = ((w5 == w29) as i64);

}
return w7;
}

unsafe fn f17(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d17(x, *f.add(3) as *mut ForgeCallee, f));
}
unsafe fn d17(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = 0;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
w5 = (*ForgeCompiled::constants(t).add(0) as i64);
{ let u = ForgeCompiled::callee(c.add(1)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d16 as *const () { d16(x, u, f, w5) } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, w5); if ForgeCompiled::threw(x) { return 0; } r };
w6 = ((r as u64) as i64);
} else {
ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 5, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w6 = (*f.add(6) as i64);
} }
w7 = ((w6 == 0) as i64);
*((*c.add(3)).table as *mut u64) = (w7 as u8 as i64) as u64;
return 0;
}

unsafe fn f18(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d18(x, *f.add(3) as *mut ForgeCallee, f));
}
unsafe fn d18(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> i64 {
let c = ForgeCompiled::code(t);
*((*c.add(0)).table as *mut u64) = (1i64 as u8 as i64) as u64;
return 0;
}

unsafe fn f19(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d19(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d19(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 10) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
if (8i64 as u64) > i32::MAX as u64 { *f.add(7) = (8i64 as u64); ForgeCompiled::fault(c, 5, 0, f); return ForgeCompiled::out(x, f); }
w6 = ForgeCompiled::allocate_array(f, 8i64, 8, (*c.add(0)).d);
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 5, 1, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = w6 as u64;
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(8) = (0i64 as u64); ForgeCompiled::fault(c, 5, 2, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = (0i64 as i32 as i64) as u64;
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(8) = (0i64 as u64); ForgeCompiled::fault(c, 5, 3, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(3) = (0i64 as i32 as i64) as u64;
return 0;
}

unsafe fn f20(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d20(x, *f.add(3) as *mut ForgeCallee, f));
}
unsafe fn d20(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 12) { return 0; }
*f.add(5) = 0;
*f.add(6) = 0;
*f.add(7) = 0;
*f.add(8) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = 0;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
w5 = ForgeCompiled::allocate(f, 4, (*c.add(0)).d); *f.add(5) = w5 as u64;
{ let u = ForgeCompiled::callee(c.add(1)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d19 as *const () { let r = d19(x, u, f.add(12), w5); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(12), w5); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 15, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
} }
*((*c.add(2)).table as *mut u64) = w5 as u64;
w6 = ForgeCompiled::allocate(f, 3, (*c.add(3)).d); *f.add(6) = w6 as u64;
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d4 as *const () { let r = d4(x, u, f.add(12), w6); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(12), w6); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 15, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
} }
*((*c.add(5)).table as *mut u64) = w6 as u64;
w7 = ForgeCompiled::allocate(f, 3, (*c.add(6)).d); *f.add(7) = w7 as u64;
{ let u = ForgeCompiled::callee(c.add(7)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d4 as *const () { let r = d4(x, u, f.add(12), w7); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(12), w7); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 15, 7, f) != c.add(8) { return ForgeCompiled::out(x, f); }
} }
*((*c.add(8)).table as *mut u64) = w7 as u64;
w8 = ForgeCompiled::allocate(f, 3, (*c.add(9)).d); *f.add(8) = w8 as u64;
{ let u = ForgeCompiled::callee(c.add(10)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d4 as *const () { let r = d4(x, u, f.add(12), w8); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(12), w8); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 15, 10, f) != c.add(11) { return ForgeCompiled::out(x, f); }
} }
*((*c.add(11)).table as *mut u64) = w8 as u64;
*((*c.add(12)).table as *mut u64) = (1i64 as i32 as i64) as u64;
*((*c.add(13)).table as *mut u64) = (0i64 as u8 as i64) as u64;
return 0;
}

unsafe fn f21(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d21(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d21(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 2, 0, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = w6 as u64;
return 0;
}

unsafe fn f22(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d22(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d22(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: f64 = 0.0;
let mut w7: f64 = 0.0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 3, 0, f); return ForgeCompiled::out(x, f); }
w6 = f64::from_bits(*(w5 as *mut u64).add(1));
w7 = (w6 * w6);
return (w7.to_bits() as i64);
}

unsafe fn f23(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d23(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d23(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 15) { return 0; }
*f.add(5) = a5 as u64;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 9, 0, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut i64).add(1));
if !(w11 == 1i64) { break 'b1; }
w8 = ForgeCompiled::allocate(f, 2, (*c.add(2)).d); *f.add(8) = w8 as u64;
{ let a = w5 as *mut u64; let at = 0i64;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(5) = (w5 as u64); *f.add(13) = (0i64 as u64); ForgeCompiled::fault(c, 9, 3, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
w9 = (*(a.add(2) as *mut i64).add(at) as i64);
}
*f.add(9) = (w9 as u64); 
if ForgeCompiled::step(c, 9, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
w12 = (*f.add(12) as i64);
if w8 == 0 { *f.add(8) = (w8 as u64); *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 9, 5, f); return ForgeCompiled::out(x, f); }
*(w8 as *mut u64).add(1) = w12 as u64;
return w8;
}
w10 = 0i64;
return w10;
}

unsafe fn f24(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d24(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d24(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: f64 = 0.0;
let mut w7: f64 = 0.0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 4, 0, f); return ForgeCompiled::out(x, f); }
w6 = f64::from_bits(*(w5 as *mut u64).add(1));
w7 = w6.sqrt();
w6 = (w7 * 3.0f64);
return (w6.to_bits() as i64);
}

unsafe fn f25(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d25(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d25(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
'b2: {
'b1: {
if !(w5 < 2i64) { break 'b1; }
w6 = (w5 as i32 as i64);
break 'b2;
}
w8 = (w5.wrapping_sub(1i64) as i32 as i64);
{ let r = d25(x, t, f, w8); if ForgeCompiled::threw(x) { return 0; }
w9 = ((r as u64) as i64);
}
w8 = (w5.wrapping_sub(2i64) as i32 as i64);
{ let r = d25(x, t, f, w8); if ForgeCompiled::threw(x) { return 0; }
w10 = ((r as u64) as i64);
}
w6 = (w9.wrapping_add(w10) as i32 as i64);

}
return w6;
}

unsafe fn f26(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d26(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d26(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 14) { return 0; }
*f.add(6) = 0;
*f.add(7) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
'b1: {
if 3i64 == 0 { *f.add(5) = (w5 as u64); *f.add(10) = (3i64 as u64); ForgeCompiled::fault(c, 9, 0, f); return ForgeCompiled::out(x, f); }
w8 = (w5.wrapping_rem(3i64) as i32 as i64);
if !(w8 == 0i64) { break 'b1; }
w6 = ForgeCompiled::allocate(f, 3, (*c.add(2)).d); *f.add(6) = w6 as u64;
w7 = (*ForgeCompiled::constants(t).add(1) as i64);
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d9 as *const () { let r = d9(x, u, f.add(14), w6, w7); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(14), w6, w7); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(6) = (w6 as u64); *f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 9, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
} }
*f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 9, 5, f);
return ForgeCompiled::out(x, f);
}
w8 = (w5.wrapping_sub(4i64) as i32 as i64);
if w8 == 0 { *f.add(8) = (w8 as u64); *f.add(12) = (10i64 as u64); ForgeCompiled::fault(c, 9, 7, f); return ForgeCompiled::out(x, f); }
w9 = (10i64.wrapping_div(w8) as i32 as i64);
return w9;
}

unsafe fn f27(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d27(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d27(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 2, 0, f); return ForgeCompiled::out(x, f); }
w6 = (*(w5 as *mut u64).add(1) as i64);
return w6;
}

unsafe fn f28(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d28(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d28(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 20) { return 0; }
*f.add(6) = 0;
*f.add(7) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
*f.add(11) = 0;
*f.add(13) = 0;
*f.add(14) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;
let mut w15: i64 = 0;
let mut w16: i64 = 0;
'b1: {
w7 = (*ForgeCompiled::constants(t).add(0) as i64); *f.add(7) = w7 as u64;
{ let u = ForgeCompiled::callee(c.add(1)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d26 as *const () { let r = d26(x, u, f.add(20), w5); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b1; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(20), w5); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b1; } r };
w8 = ((r as u64) as i64);
} else {
*f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 26, 1, f) != c.add(5) { break 'b1; }
w8 = (*f.add(8) as i64);
} }

*f.add(8) = (w8 as u64); 
if ForgeCompiled::step(c, 26, 5, f) != c.add(6) { break 'b1; }
w9 = (*f.add(9) as i64);

if ForgeCompiled::step(c, 26, 6, f) != c.add(7) { break 'b1; }
w10 = (*f.add(10) as i64);
w15 = (*((*c.add(7)).table as *mut u64) as i64);
w16 = (w15.wrapping_add(1i64) as i32 as i64);
*((*c.add(9)).table as *mut u64) = (w16 as i32 as i64) as u64;
return w10;
}
'b6: {
'b5: {
'b4: {
'b3: {
w11 = (*f.add(4) as i64); *f.add(11) = w11 as u64;

if ForgeCompiled::step(c, 26, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
w15 = (*f.add(15) as i64);
if w15 != 0 { break 'b3; }
break 'b4;
}
w6 = w11;
{ let u = ForgeCompiled::callee(c.add(12)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d27 as *const () { let r = d27(x, u, f.add(20), w6); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b5; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(20), w6); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b5; } r };
w13 = ((r as u64) as i64);
} else {
*f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 26, 12, f) != c.add(22) { break 'b5; }
w13 = (*f.add(13) as i64);
} }
break 'b6;
}
w15 = (*((*c.add(13)).table as *mut u64) as i64);
w16 = (w15.wrapping_add(1i64) as i32 as i64);
*((*c.add(15)).table as *mut u64) = (w16 as i32 as i64) as u64;
ForgeCompiled::fault(c, 26, 16, f);
return ForgeCompiled::out(x, f);
}
w14 = (*f.add(4) as i64);
w15 = (*((*c.add(18)).table as *mut u64) as i64);
w16 = (w15.wrapping_add(1i64) as i32 as i64);
*((*c.add(20)).table as *mut u64) = (w16 as i32 as i64) as u64;
ForgeCompiled::fault(c, 26, 21, f);
return ForgeCompiled::out(x, f);
}
w15 = (*((*c.add(22)).table as *mut u64) as i64);
w16 = (w15.wrapping_add(1i64) as i32 as i64);
*((*c.add(24)).table as *mut u64) = (w16 as i32 as i64) as u64;
return w13;
}

unsafe fn f29(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d29(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d29(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 17) { return 0; }
*f.add(5) = a5 as u64;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;
'b2: {
w8 = (0i64 as i32 as i64);
w9 = (0i64 as i32 as i64);
if !(w9 < w6) { break 'b2; }

'l1: loop {
w13 = w8;
{ let u = ForgeCompiled::delegated(w5 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if *(w5 as *mut i64).add(1) != 0 { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(17), *(w5 as *mut i64).add(1), w9) } else { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(17), w9) }; if ForgeCompiled::threw(x) { return 0; }
w14 = ((r as u64) as i64);
} else {
*f.add(5) = (w5 as u64); *f.add(9) = (w9 as u64); if ForgeCompiled::call(c, 9, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
w14 = (*f.add(14) as i64);
} }
w8 = (w13.wrapping_add(w14) as i32 as i64);
w9 = (w9.wrapping_add(1i64) as i32 as i64);
ForgeCompiled::tick(x, t);
if w9 < w6 { continue 'l1; }
break 'b2;
}
}
return w8;
}

unsafe fn f30(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d30(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d30(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
return 0;
}

unsafe fn f31(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d31(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d31(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 18) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
*f.add(8) = 0;
*f.add(10) = 0;
*f.add(11) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;
let mut turns = 0i32;
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 19, 0, f); return ForgeCompiled::out(x, f); }
w8 = (*(w5 as *mut u64).add(1) as i64);
if w8 == 0 { *f.add(8) = (w8 as u64); ForgeCompiled::fault(c, 19, 1, f); return ForgeCompiled::out(x, f); }
w12 = (*(w8 as *mut i64).add(1));
w13 = (w12.wrapping_mul(2i64) as i32 as i64);
if (w13 as u64) > i32::MAX as u64 { *f.add(13) = (w13 as u64); ForgeCompiled::fault(c, 19, 3, f); return ForgeCompiled::out(x, f); }
w6 = ForgeCompiled::allocate_array(f, w13, 8, (*c.add(3)).d);
w7 = (0i64 as i32 as i64);

'b2: {
'l1: loop {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 19, 5, f); return ForgeCompiled::out(x, f); }
w12 = (*(w5 as *mut u64).add(3) as i64);
if !(w7 < w12) { break 'b2; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 19, 7, f); return ForgeCompiled::out(x, f); }
w10 = (*(w5 as *mut u64).add(1) as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 19, 8, f); return ForgeCompiled::out(x, f); }
w12 = (*(w5 as *mut u64).add(2) as i64);
w13 = (w12.wrapping_add(w7) as i32 as i64);
if w10 == 0 { *f.add(10) = (w10 as u64); ForgeCompiled::fault(c, 19, 10, f); return ForgeCompiled::out(x, f); }
w12 = (*(w10 as *mut i64).add(1));
if w12 == 0 { *f.add(12) = (w12 as u64); *f.add(13) = (w13 as u64); ForgeCompiled::fault(c, 19, 11, f); return ForgeCompiled::out(x, f); }
w14 = (w13.wrapping_rem(w12) as i32 as i64);
{ let a = w10 as *mut u64; let at = w14;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(10) = (w10 as u64); *f.add(14) = (w14 as u64); ForgeCompiled::fault(c, 19, 12, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
w11 = (*(a.add(2) as *mut i64).add(at) as i64);
}
{ let a = w6 as *mut u64; let at = w7;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(6) = (w6 as u64); *f.add(7) = (w7 as u64); *f.add(11) = (w11 as u64); ForgeCompiled::fault(c, 19, 13, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
*(a.add(2) as *mut i64).add(at) = w11 as i64;
}
w7 = (w7.wrapping_add(1i64) as i32 as i64);
turns += 1; if turns == 1024 { turns = 0; ForgeCompiled::charge(x, t, 1024); }
continue 'l1;
}
}
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 19, 16, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = w6 as u64;
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(16) = (0i64 as u64); ForgeCompiled::fault(c, 19, 17, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = (0i64 as i32 as i64) as u64;
return 0;
}

unsafe fn f32(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d32(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d32(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 16) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(9) = 0;
*f.add(10) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 15, 0, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut u64).add(3) as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 15, 1, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(1) as i64);
if w9 == 0 { *f.add(9) = (w9 as u64); ForgeCompiled::fault(c, 15, 2, f); return ForgeCompiled::out(x, f); }
w12 = (*(w9 as *mut i64).add(1));
if !(w11 == w12) { break 'b1; }
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d31 as *const () { let r = d31(x, u, f.add(16), w5); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(16), w5); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 15, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
} }

}
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 15, 5, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut u64).add(2) as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 15, 6, f); return ForgeCompiled::out(x, f); }
w12 = (*(w5 as *mut u64).add(3) as i64);
w13 = (w11.wrapping_add(w12) as i32 as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 15, 8, f); return ForgeCompiled::out(x, f); }
w10 = (*(w5 as *mut u64).add(1) as i64);
if w10 == 0 { *f.add(10) = (w10 as u64); ForgeCompiled::fault(c, 15, 9, f); return ForgeCompiled::out(x, f); }
w11 = (*(w10 as *mut i64).add(1));
if w11 == 0 { *f.add(11) = (w11 as u64); *f.add(13) = (w13 as u64); ForgeCompiled::fault(c, 15, 10, f); return ForgeCompiled::out(x, f); }
w14 = (w13.wrapping_rem(w11) as i32 as i64);
{ let a = w10 as *mut u64; let at = w14;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(6) = (w6 as u64); *f.add(10) = (w10 as u64); *f.add(14) = (w14 as u64); ForgeCompiled::fault(c, 15, 11, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
*(a.add(2) as *mut i64).add(at) = w6 as i64;
}
w14 = (w12.wrapping_add(1i64) as i32 as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(14) = (w14 as u64); ForgeCompiled::fault(c, 15, 13, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(3) = (w14 as i32 as i64) as u64;
return 0;
}

unsafe fn f33(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d33(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d33(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 12) { return 0; }
*f.add(5) = a5 as u64;
*f.add(8) = 0;
*f.add(9) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
'b1: {
w8 = (*((*c.add(0)).table as *mut u64) as i64);
if w8 == 0 { *f.add(8) = (w8 as u64); ForgeCompiled::fault(c, 7, 1, f); return ForgeCompiled::out(x, f); }
w10 = (*(w8 as *mut u64).add(3) as i64);
if !(w10 == 0i64) { break 'b1; }

if ForgeCompiled::step(c, 7, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }

}
w9 = (*((*c.add(4)).table as *mut u64) as i64);
{ let u = ForgeCompiled::callee(c.add(5)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d32 as *const () { let r = d32(x, u, f.add(12), w9, w5); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(12), w9, w5); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(5) = (w5 as u64); *f.add(9) = (w9 as u64); if ForgeCompiled::call(c, 7, 5, f) != c.add(6) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f34(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d34(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d34(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
'b1: {
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 17, 0, f); return ForgeCompiled::out(x, f); }
w8 = (*(w5 as *mut u64).add(4) as i64);
if !(w8 == 0i64) { break 'b1; }
return 0;
}
if !ForgeCompiled::enter(x, t, f, 15) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
*f.add(7) = 0;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
*f.add(11) = 0;
{ let u = ForgeCompiled::callee(c.add(3)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d5 as *const () { let r = d5(x, u, f.add(15), w8); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(15), w8); if ForgeCompiled::threw(x) { return 0; } r };
w6 = ((r as u64) as i64); *f.add(6) = w6 as u64;
} else {
*f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 17, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
w6 = (*f.add(6) as i64);
} }

'b4: {
'b3: {
'l2: loop {
{ let u = ForgeCompiled::target(c.add(4), w6 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(15), w6); if ForgeCompiled::threw(x) { return 0; }
w12 = ((r as u64) as i64);
} else {
*f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 17, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
w12 = (*f.add(12) as i64);
} }
if !(w12 != 0) { break 'b3; }
{ let u = ForgeCompiled::target(c.add(6), w6 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(15), w6); if ForgeCompiled::threw(x) { return 0; }
w7 = ((r as u64) as i64);
} else {
*f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 17, 6, f) != c.add(7) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);
} }
{ let u = ForgeCompiled::callee(c.add(7)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d33 as *const () { let r = d33(x, u, f.add(15), w7); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b4; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(15), w7); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b4; } r };
} else {
*f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 17, 7, f) != c.add(14) { break 'b4; }
} }

ForgeCompiled::tick(x, t);
continue 'l2;
}
}
w11 = 0i64;
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(11) = (w11 as u64); ForgeCompiled::fault(c, 17, 9, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(4) = w11 as u64;
return 0;
}
'b7: {
'b6: {
w9 = (*f.add(4) as i64);

if ForgeCompiled::step(c, 17, 12, f) != c.add(13) { break 'b6; }
break 'b7;
}
w10 = (*f.add(4) as i64);

}
ForgeCompiled::fault(c, 17, 16, f);
return ForgeCompiled::out(x, f);
}

unsafe fn f35(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d35(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d35(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
'b1: {
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 7, 0, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(1) as i64);
if !(w9 != 0i64) { break 'b1; }
return 0;
}
if !ForgeCompiled::begin(x, t, f) { return 0; }
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 7, 3, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = w6 as u64;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(10) = (1i64 as u64); ForgeCompiled::fault(c, 7, 4, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = (1i64 as i32 as i64) as u64;
{ let u = ForgeCompiled::callee(c.add(5)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d34 as *const () { let r = d34(x, u, f, w5); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, w5); if ForgeCompiled::threw(x) { return 0; } r };
} else {
ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 7, 5, f) != c.add(6) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f36(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d36(x, *f.add(3) as *mut ForgeCallee, f));
}
unsafe fn d36(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 11) { return 0; }
*f.add(5) = 0;
*f.add(7) = 0;
*f.add(8) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
w7 = ForgeCompiled::allocate(f, 6, (*c.add(0)).d); *f.add(7) = w7 as u64;
{ let u = ForgeCompiled::callee(c.add(1)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d30 as *const () { d30(x, u, f.add(11), w7) } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(11), w7); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 6, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
} }
w5 = w7; *f.add(5) = w5 as u64;
w8 = 0i64;
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d10 as *const () { let r = d10(x, u, f.add(11), w5, w8); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(11), w5, w8); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(5) = (w5 as u64); *f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 6, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
} }
return w5;
}

unsafe fn f37(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d37(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d37(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 5, 0, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(1) as i64);
if w9 == 0 { ForgeCompiled::frame(x, t, f); *f.add(6) = (w6 as u64); *f.add(9) = (w9 as u64); ForgeCompiled::fault(c, 5, 1, f); return ForgeCompiled::out(x, f); }
*(w9 as *mut u64).add(3) = w6 as u64;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 5, 2, f); return ForgeCompiled::out(x, f); }
w10 = (*(w5 as *mut u64).add(1) as i64);
{ let u = ForgeCompiled::callee(c.add(3)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d58 as *const () { let r = d58(x, u, f, w10); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, w10); if ForgeCompiled::threw(x) { return 0; } r };
} else {
ForgeCompiled::frame(x, t, f); *f.add(10) = (w10 as u64); if ForgeCompiled::call(c, 5, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f38(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d38(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d38(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 5, 0, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(1) as i64);
if w9 == 0 { ForgeCompiled::frame(x, t, f); *f.add(6) = (w6 as u64); *f.add(9) = (w9 as u64); ForgeCompiled::fault(c, 5, 1, f); return ForgeCompiled::out(x, f); }
*(w9 as *mut u64).add(4) = w6 as u64;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 5, 2, f); return ForgeCompiled::out(x, f); }
w10 = (*(w5 as *mut u64).add(1) as i64);
{ let u = ForgeCompiled::callee(c.add(3)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d58 as *const () { let r = d58(x, u, f, w10); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, w10); if ForgeCompiled::threw(x) { return 0; } r };
} else {
ForgeCompiled::frame(x, t, f); *f.add(10) = (w10 as u64); if ForgeCompiled::call(c, 5, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f39(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d39(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d39(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
'b2: {
'b1: {
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 11, 0, f); return ForgeCompiled::out(x, f); }
w6 = (*(w5 as *mut u64).add(1) as i64);
if w6 == 0 { ForgeCompiled::frame(x, t, f); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 11, 1, f); return ForgeCompiled::out(x, f); }
w11 = (*(w6 as *mut u64).add(1) as i64);
if !(w11 == 1i64) { break 'b1; }
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 11, 3, f); return ForgeCompiled::out(x, f); }
w7 = (*(w5 as *mut u64).add(2) as i64);
if w6 == 0 { ForgeCompiled::frame(x, t, f); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 11, 4, f); return ForgeCompiled::out(x, f); }
w8 = (*(w6 as *mut u64).add(2) as i64);
{ let u = ForgeCompiled::delegated(w7 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if *(w7 as *mut i64).add(1) != 0 { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f, *(w7 as *mut i64).add(1), w8) } else { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, w8) }; if ForgeCompiled::threw(x) { return 0; }
} else {
ForgeCompiled::frame(x, t, f); *f.add(7) = (w7 as u64); *f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 11, 5, f) != c.add(6) { return ForgeCompiled::out(x, f); }
} }
break 'b2;
}
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 11, 7, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(3) as i64);
if w6 == 0 { ForgeCompiled::frame(x, t, f); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 11, 8, f); return ForgeCompiled::out(x, f); }
w10 = (*(w6 as *mut u64).add(3) as i64);
{ let u = ForgeCompiled::delegated(w9 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if *(w9 as *mut i64).add(1) != 0 { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f, *(w9 as *mut i64).add(1), w10) } else { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, w10) }; if ForgeCompiled::threw(x) { return 0; }
} else {
ForgeCompiled::frame(x, t, f); *f.add(9) = (w9 as u64); *f.add(10) = (w10 as u64); if ForgeCompiled::call(c, 11, 9, f) != c.add(10) { return ForgeCompiled::out(x, f); }
} }

}
return 0;
}

unsafe fn f40(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d40(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d40(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 18) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(10) = 0;
*f.add(12) = 0;
*f.add(13) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w10: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;
let mut w15: i64 = 0;
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 14, 0, f); return ForgeCompiled::out(x, f); }
w10 = (*(w5 as *mut u64).add(1) as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 14, 1, f); return ForgeCompiled::out(x, f); }
w14 = (*(w5 as *mut u64).add(2) as i64);
*f.add(10) = (w10 as u64); *f.add(14) = (w14 as u64); 
if ForgeCompiled::step(c, 14, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w15 = (*f.add(15) as i64);
if !(w15 != 0) { break 'b1; }
return 0;
}
w8 = (0i64 as i32 as i64);

'b3: {
'l2: loop {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 14, 6, f); return ForgeCompiled::out(x, f); }
w14 = (*(w5 as *mut u64).add(2) as i64);
if !(w8 < w14) { break 'b3; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 14, 8, f); return ForgeCompiled::out(x, f); }
w12 = (*(w5 as *mut u64).add(1) as i64);
{ let a = w12 as *mut u64; let at = w8;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(8) = (w8 as u64); *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 14, 9, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
w13 = (*(a.add(2) as *mut i64).add(at) as i64);
}
{ let a = w6 as *mut u64; let at = w8;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(6) = (w6 as u64); *f.add(8) = (w8 as u64); *f.add(13) = (w13 as u64); ForgeCompiled::fault(c, 14, 10, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
*(a.add(2) as *mut i64).add(at) = w13 as i64;
}
w8 = (w8.wrapping_add(1i64) as i32 as i64);
ForgeCompiled::tick(x, t);
continue 'l2;
}
}
return 0;
}

unsafe fn f41(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d41(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d41(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut turns = 0i32;
'b1: {
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 0, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(1) as i64);
if w9 == 0 { ForgeCompiled::frame(x, t, f); *f.add(9) = (w9 as u64); ForgeCompiled::fault(c, 12, 1, f); return ForgeCompiled::out(x, f); }
w10 = (*(w9 as *mut i64).add(1));
if !(w6 <= w10) { break 'b1; }
return 0;
}
'b3: {
w7 = (w10.wrapping_mul(2i64) as i32 as i64);
if !ForgeCompiled::enter(x, t, f, 12) { return 0; }
*f.add(5) = a5 as u64;
*f.add(8) = 0;
*f.add(9) = 0;
if !(w7 < w6) { break 'b3; }

'l2: loop {
w7 = (w7.wrapping_mul(2i64) as i32 as i64);
turns += 1; if turns == 1024 { turns = 0; ForgeCompiled::charge(x, t, 1024); }
if w7 < w6 { continue 'l2; }
break 'b3;
}
}
if (w7 as u64) > i32::MAX as u64 { *f.add(7) = (w7 as u64); ForgeCompiled::fault(c, 12, 8, f); return ForgeCompiled::out(x, f); }
w8 = ForgeCompiled::allocate_array(f, w7, 8, (*c.add(8)).d); *f.add(8) = w8 as u64;
{ let u = ForgeCompiled::callee(c.add(9)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d40 as *const () { let r = d40(x, u, f.add(12), w5, w8); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(12), w5, w8); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(5) = (w5 as u64); *f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 12, 9, f) != c.add(10) { return ForgeCompiled::out(x, f); }
} }
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(8) = (w8 as u64); ForgeCompiled::fault(c, 12, 10, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = w8 as u64;
return 0;
}

unsafe fn f42(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d42(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d42(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 15) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(10) = 0;
*f.add(11) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 0, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(2) as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 1, f); return ForgeCompiled::out(x, f); }
w10 = (*(w5 as *mut u64).add(1) as i64);
if w10 == 0 { *f.add(10) = (w10 as u64); ForgeCompiled::fault(c, 12, 2, f); return ForgeCompiled::out(x, f); }
w12 = (*(w10 as *mut i64).add(1));
if !(w9 == w12) { break 'b1; }
w12 = (w9.wrapping_add(1i64) as i32 as i64);
{ let u = ForgeCompiled::callee(c.add(5)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d41 as *const () { let r = d41(x, u, f.add(15), w5, w12); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(15), w5, w12); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(5) = (w5 as u64); *f.add(12) = (w12 as u64); if ForgeCompiled::call(c, 12, 5, f) != c.add(6) { return ForgeCompiled::out(x, f); }
} }

}
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 6, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut u64).add(1) as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 7, f); return ForgeCompiled::out(x, f); }
w12 = (*(w5 as *mut u64).add(2) as i64);
{ let a = w11 as *mut u64; let at = w12;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(6) = (w6 as u64); *f.add(11) = (w11 as u64); *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 12, 8, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
*(a.add(2) as *mut i64).add(at) = w6 as i64;
}
w13 = (w12.wrapping_add(1i64) as i32 as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(13) = (w13 as u64); ForgeCompiled::fault(c, 12, 10, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = (w13 as i32 as i64) as u64;
return 0;
}

unsafe fn f43(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d43(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d43(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 15) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(9) = 0;
*f.add(10) = 0;
*f.add(11) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
'b3: {
'b2: {
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(13) = (1i64 as u64); ForgeCompiled::fault(c, 13, 0, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(5) = (1i64 as u8 as i64) as u64;
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 13, 1, f); return ForgeCompiled::out(x, f); }
w12 = (*(w5 as *mut u64).add(1) as i64);
if !(w12 == 0i64) { break 'b1; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 13, 3, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(4) as i64);
if w9 == 0i64 { break 'b2; }
break 'b3;
}
{ let u = ForgeCompiled::callee(c.add(5)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d33 as *const () { let r = d33(x, u, f.add(15), w6); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(15), w6); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 13, 5, f) != c.add(6) { return ForgeCompiled::out(x, f); }
} }
return 0;
}
w10 = ForgeCompiled::allocate(f, 3, (*c.add(7)).d); *f.add(10) = w10 as u64;
{ let u = ForgeCompiled::callee(c.add(8)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d4 as *const () { let r = d4(x, u, f.add(15), w10); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(15), w10); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(10) = (w10 as u64); if ForgeCompiled::call(c, 13, 8, f) != c.add(9) { return ForgeCompiled::out(x, f); }
} }
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(10) = (w10 as u64); ForgeCompiled::fault(c, 13, 9, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(4) = w10 as u64;

}
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 13, 10, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut u64).add(4) as i64);
{ let u = ForgeCompiled::callee(c.add(11)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d42 as *const () { let r = d42(x, u, f.add(15), w11, w6); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(15), w11, w6); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(6) = (w6 as u64); *f.add(11) = (w11 as u64); if ForgeCompiled::call(c, 13, 11, f) != c.add(12) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f44(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d44(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64, *f.add(7) as i64));
}
unsafe fn d44(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64, a7: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 15) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(7) = a7 as u64;
*f.add(12) = 0;
*f.add(13) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = a7;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
w12 = ForgeCompiled::allocate(f, 4, (*c.add(0)).d);
if w12 == 0 { *f.add(5) = (w5 as u64); *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 7, 1, f); return ForgeCompiled::out(x, f); }
*(w12 as *mut u64).add(1) = w5 as u64;
if w12 == 0 { *f.add(6) = (w6 as u64); *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 7, 2, f); return ForgeCompiled::out(x, f); }
*(w12 as *mut u64).add(2) = w6 as u64;
if w12 == 0 { *f.add(7) = (w7 as u64); *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 7, 3, f); return ForgeCompiled::out(x, f); }
*(w12 as *mut u64).add(3) = w7 as u64;
*f.add(12) = (w12 as u64); 
if ForgeCompiled::step(c, 7, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
w13 = (*f.add(13) as i64);
{ let u = ForgeCompiled::callee(c.add(5)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d43 as *const () { let r = d43(x, u, f.add(15), w5, w13); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(15), w5, w13); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(5) = (w5 as u64); *f.add(13) = (w13 as u64); if ForgeCompiled::call(c, 7, 5, f) != c.add(6) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f45(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d45(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d45(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 14) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
*f.add(7) = 0;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
*f.add(11) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
'b2: {
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 0, f); return ForgeCompiled::out(x, f); }
w6 = (*(w5 as *mut u64).add(1) as i64);
if w6 == 0 { *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 12, 1, f); return ForgeCompiled::out(x, f); }
w12 = (*(w6 as *mut u64).add(1) as i64);
if !(w12 == 1i64) { break 'b1; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 3, f); return ForgeCompiled::out(x, f); }
w7 = (*(w5 as *mut u64).add(2) as i64); *f.add(7) = w7 as u64;
if w6 == 0 { *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 12, 4, f); return ForgeCompiled::out(x, f); }
w8 = (*(w6 as *mut u64).add(2) as i64);
*f.add(8) = (w8 as u64); 
if ForgeCompiled::step(c, 12, 5, f) != c.add(6) { return ForgeCompiled::out(x, f); }
w9 = (*f.add(9) as i64);
{ let u = ForgeCompiled::delegated(w7 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if *(w7 as *mut i64).add(1) != 0 { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(14), *(w7 as *mut i64).add(1), w9) } else { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(14), w9) }; if ForgeCompiled::threw(x) { return 0; }
} else {
*f.add(7) = (w7 as u64); *f.add(9) = (w9 as u64); if ForgeCompiled::call(c, 12, 6, f) != c.add(7) { return ForgeCompiled::out(x, f); }
} }
break 'b2;
}
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 8, f); return ForgeCompiled::out(x, f); }
w10 = (*(w5 as *mut u64).add(3) as i64);
if w6 == 0 { *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 12, 9, f); return ForgeCompiled::out(x, f); }
w11 = (*(w6 as *mut u64).add(3) as i64);
{ let u = ForgeCompiled::delegated(w10 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if *(w10 as *mut i64).add(1) != 0 { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(14), *(w10 as *mut i64).add(1), w11) } else { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(14), w11) }; if ForgeCompiled::threw(x) { return 0; }
} else {
*f.add(10) = (w10 as u64); *f.add(11) = (w11 as u64); if ForgeCompiled::call(c, 12, 10, f) != c.add(11) { return ForgeCompiled::out(x, f); }
} }

}
return 0;
}

unsafe fn f46(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d46(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64, *f.add(7) as i64));
}
unsafe fn d46(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64, a7: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = a7;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
{ let u = ForgeCompiled::callee(c.add(0)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d44 as *const () { let r = d44(x, u, f, w5, w6, w7); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64, i64) -> i64>(p)(x, u, f, w5, w6, w7); if ForgeCompiled::threw(x) { return 0; } r };
} else {
ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); *f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 2, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f47(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d47(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d47(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 13) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
*f.add(7) = 0;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
'b2: {
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 0, f); return ForgeCompiled::out(x, f); }
w6 = (*(w5 as *mut u64).add(1) as i64);
if w6 == 0 { *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 12, 1, f); return ForgeCompiled::out(x, f); }
w11 = (*(w6 as *mut u64).add(1) as i64);
if !(w11 == 1i64) { break 'b1; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 3, f); return ForgeCompiled::out(x, f); }
w7 = (*(w5 as *mut u64).add(2) as i64); *f.add(7) = w7 as u64;
if w6 == 0 { *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 12, 4, f); return ForgeCompiled::out(x, f); }
w11 = (*(w6 as *mut u64).add(2) as i64);
*f.add(11) = (w11 as u64); 
if ForgeCompiled::step(c, 12, 5, f) != c.add(6) { return ForgeCompiled::out(x, f); }
w8 = (*f.add(8) as i64);
{ let u = ForgeCompiled::delegated(w7 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if *(w7 as *mut i64).add(1) != 0 { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(13), *(w7 as *mut i64).add(1), w8) } else { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(13), w8) }; if ForgeCompiled::threw(x) { return 0; }
} else {
*f.add(7) = (w7 as u64); *f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 12, 6, f) != c.add(7) { return ForgeCompiled::out(x, f); }
} }
break 'b2;
}
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 8, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(3) as i64);
if w6 == 0 { *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 12, 9, f); return ForgeCompiled::out(x, f); }
w10 = (*(w6 as *mut u64).add(3) as i64);
{ let u = ForgeCompiled::delegated(w9 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if *(w9 as *mut i64).add(1) != 0 { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(13), *(w9 as *mut i64).add(1), w10) } else { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(13), w10) }; if ForgeCompiled::threw(x) { return 0; }
} else {
*f.add(9) = (w9 as u64); *f.add(10) = (w10 as u64); if ForgeCompiled::call(c, 12, 10, f) != c.add(11) { return ForgeCompiled::out(x, f); }
} }

}
return 0;
}

unsafe fn f48(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d48(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d48(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 15) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(9) = 0;
*f.add(10) = 0;
*f.add(11) = 0;
*f.add(12) = 0;
*f.add(13) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
w9 = w6; *f.add(9) = w9 as u64;
w10 = ForgeCompiled::allocate(f, 2, (*c.add(1)).d);
if w10 == 0 { *f.add(5) = (w5 as u64); *f.add(10) = (w10 as u64); ForgeCompiled::fault(c, 9, 2, f); return ForgeCompiled::out(x, f); }
*(w10 as *mut u64).add(1) = w5 as u64;
*f.add(10) = (w10 as u64); 
if ForgeCompiled::step(c, 9, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
w11 = (*f.add(11) as i64);
w12 = ForgeCompiled::allocate(f, 2, (*c.add(4)).d);
if w12 == 0 { *f.add(5) = (w5 as u64); *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 9, 5, f); return ForgeCompiled::out(x, f); }
*(w12 as *mut u64).add(1) = w5 as u64;
*f.add(12) = (w12 as u64); 
if ForgeCompiled::step(c, 9, 6, f) != c.add(7) { return ForgeCompiled::out(x, f); }
w13 = (*f.add(13) as i64);
{ let u = ForgeCompiled::target(c.add(7), w9 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64, i64) -> i64>(p)(x, u, f.add(15), w9, w11, w13); if ForgeCompiled::threw(x) { return 0; }
} else {
*f.add(9) = (w9 as u64); *f.add(11) = (w11 as u64); *f.add(13) = (w13 as u64); if ForgeCompiled::call(c, 9, 7, f) != c.add(8) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f49(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d49(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d49(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
'b1: {
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 10, 0, f); return ForgeCompiled::out(x, f); }
w8 = (*(w5 as *mut u64).add(4) as i64);
if !(w8 != 0i64) { break 'b1; }
w6 = w8;
w10 = 0i64;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(10) = (w10 as u64); ForgeCompiled::fault(c, 10, 4, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(4) = w10 as u64;
ForgeCompiled::frame(x, t, f); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 10, 5, f);
return ForgeCompiled::out(x, f);
}
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 10, 6, f); return ForgeCompiled::out(x, f); }
w7 = (*(w5 as *mut u64).add(3) as i64);
w11 = 0i64;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(11) = (w11 as u64); ForgeCompiled::fault(c, 10, 8, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(3) = w11 as u64;
return w7;
}

unsafe fn f50(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d50(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d50(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 11) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(9) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w9: i64 = 0;

if ForgeCompiled::step(c, 3, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w9 = (*f.add(9) as i64);
{ let u = ForgeCompiled::callee(c.add(1)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d35 as *const () { let r = d35(x, u, f.add(11), w5, w9); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(11), w5, w9); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(5) = (w5 as u64); *f.add(9) = (w9 as u64); if ForgeCompiled::call(c, 3, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f51(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d51(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d51(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
'b1: {
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 7, 0, f); return ForgeCompiled::out(x, f); }
w7 = (*(w5 as *mut u64).add(1) as i64);
if !(w7 != 0i64) { break 'b1; }
return 0;
}
if !ForgeCompiled::begin(x, t, f) { return 0; }
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 7, 3, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = (w6 as i32 as i64) as u64;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(8) = (1i64 as u64); ForgeCompiled::fault(c, 7, 4, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = (1i64 as i32 as i64) as u64;
{ let u = ForgeCompiled::callee(c.add(5)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d34 as *const () { let r = d34(x, u, f, w5); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, w5); if ForgeCompiled::threw(x) { return 0; } r };
} else {
ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 7, 5, f) != c.add(6) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f52(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d52(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d52(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 11) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w9: i64 = 0;

if ForgeCompiled::step(c, 3, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w9 = (*f.add(9) as i64);
{ let u = ForgeCompiled::callee(c.add(1)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d51 as *const () { let r = d51(x, u, f.add(11), w5, w9); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(11), w5, w9); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(5) = (w5 as u64); *f.add(9) = (w9 as u64); if ForgeCompiled::call(c, 3, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f53(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d53(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d53(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 16) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(7) = 0;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
'b3: {
'b2: {
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 14, 0, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut u64).add(1) as i64);
match w11 {
0i64 => { break 'b1; }
1i64 => { break 'b3; }
_ => { break 'b2; }
}
}
{ let u = ForgeCompiled::callee(c.add(2)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d36 as *const () { let r = d36(x, u, f.add(16)); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64>(p)(x, u, f.add(16)); if ForgeCompiled::threw(x) { return 0; } r };
w7 = ((r as u64) as i64);
} else {
if ForgeCompiled::call(c, 14, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);
} }
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(13) = (1i64 as u64); ForgeCompiled::fault(c, 14, 3, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = (1i64 as i32 as i64) as u64;
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d48 as *const () { let r = d48(x, u, f.add(16), w6, w7); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(16), w6, w7); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(6) = (w6 as u64); *f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 14, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
} }
return 0;
}
return 0;
}
{ let u = ForgeCompiled::callee(c.add(7)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d49 as *const () { let r = d49(x, u, f.add(16), w6); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(16), w6); if ForgeCompiled::threw(x) { return 0; } r };
w8 = ((r as u64) as i64);
} else {
*f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 14, 7, f) != c.add(8) { return ForgeCompiled::out(x, f); }
w8 = (*f.add(8) as i64);
} }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 14, 8, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut u64).add(2) as i64);
w12 = (w11.wrapping_mul(2i64) as i32 as i64);
*f.add(12) = (w12 as u64); 
if ForgeCompiled::step(c, 14, 10, f) != c.add(11) { return ForgeCompiled::out(x, f); }
w9 = (*f.add(9) as i64);
if w6 == 0 { *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 14, 11, f); return ForgeCompiled::out(x, f); }
w10 = (*(w6 as *mut u64).add(2) as i64);
{ let u = ForgeCompiled::target(c.add(12), w10 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(16), w10, w9); if ForgeCompiled::threw(x) { return 0; }
} else {
*f.add(9) = (w9 as u64); *f.add(10) = (w10 as u64); if ForgeCompiled::call(c, 14, 12, f) != c.add(13) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f54(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d54(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d54(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 18) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(7) = 0;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
*f.add(11) = 0;
*f.add(12) = 0;
*f.add(13) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;
'b3: {
'b2: {
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 18, 0, f); return ForgeCompiled::out(x, f); }
w14 = (*(w5 as *mut u64).add(1) as i64);
match w14 {
0i64 => { break 'b1; }
1i64 => { break 'b3; }
_ => { break 'b2; }
}
}
w7 = (*((*c.add(2)).table as *mut u64) as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(7) = (w7 as u64); ForgeCompiled::fault(c, 18, 3, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = w7 as u64;
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d60 as *const () { let r = d60(x, u, f.add(18), 21i64); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(18), 21i64); if ForgeCompiled::threw(x) { return 0; } r };
w8 = ((r as u64) as i64);
} else {
*f.add(15) = (21i64 as u64); if ForgeCompiled::call(c, 18, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
w8 = (*f.add(8) as i64);
} }
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(16) = (1i64 as u64); ForgeCompiled::fault(c, 18, 5, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = (1i64 as i32 as i64) as u64;
{ let u = ForgeCompiled::callee(c.add(6)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d48 as *const () { let r = d48(x, u, f.add(18), w6, w8); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(18), w6, w8); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(6) = (w6 as u64); *f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 18, 6, f) != c.add(7) { return ForgeCompiled::out(x, f); }
} }
return 0;
}
return 0;
}
{ let u = ForgeCompiled::callee(c.add(9)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d49 as *const () { let r = d49(x, u, f.add(18), w6); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(18), w6); if ForgeCompiled::threw(x) { return 0; } r };
w9 = ((r as u64) as i64);
} else {
*f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 18, 9, f) != c.add(10) { return ForgeCompiled::out(x, f); }
w9 = (*f.add(9) as i64);
} }
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(9) = (w9 as u64); ForgeCompiled::fault(c, 18, 10, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(3) = w9 as u64;
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 18, 11, f); return ForgeCompiled::out(x, f); }
w10 = (*(w5 as *mut u64).add(2) as i64); *f.add(10) = w10 as u64;
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 18, 12, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut u64).add(3) as i64);
*f.add(11) = (w11 as u64); 
if ForgeCompiled::step(c, 18, 13, f) != c.add(14) { return ForgeCompiled::out(x, f); }
w14 = (*f.add(14) as i64);
*f.add(14) = (w14 as u64); 
if ForgeCompiled::step(c, 18, 14, f) != c.add(15) { return ForgeCompiled::out(x, f); }
w12 = (*f.add(12) as i64);
if w6 == 0 { *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 18, 15, f); return ForgeCompiled::out(x, f); }
w13 = (*(w6 as *mut u64).add(2) as i64);
{ let u = ForgeCompiled::target(c.add(16), w13 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(18), w13, w12); if ForgeCompiled::threw(x) { return 0; }
} else {
*f.add(12) = (w12 as u64); *f.add(13) = (w13 as u64); if ForgeCompiled::call(c, 18, 16, f) != c.add(17) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f55(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d55(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d55(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
'b1: {
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 7, 0, f); return ForgeCompiled::out(x, f); }
w8 = (*(w5 as *mut u64).add(1) as i64);
w9 = ((w8 == 2i64) as i64);
w6 = (w9 as u8 as i64);
if !(w9 != 0) { break 'b1; }
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 7, 4, f); return ForgeCompiled::out(x, f); }
w8 = (*(w5 as *mut u64).add(5) as i64);
w6 = ((w8 == 0) as i64);

}
return w6;
}

unsafe fn f56(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d56(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d56(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 12) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
*f.add(7) = 0;
*f.add(8) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
'b2: {
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 8, 0, f); return ForgeCompiled::out(x, f); }
w7 = (*(w5 as *mut u64).add(1) as i64);
{ let u = ForgeCompiled::callee(c.add(1)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d55 as *const () { let r = d55(x, u, f.add(12), w7); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(12), w7); if ForgeCompiled::threw(x) { return 0; } r };
w9 = ((r as u64) as i64);
} else {
*f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 8, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w9 = (*f.add(9) as i64);
} }
if !(w9 != 0) { break 'b1; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 8, 3, f); return ForgeCompiled::out(x, f); }
w8 = (*(w5 as *mut u64).add(1) as i64);
if w8 == 0 { *f.add(8) = (w8 as u64); ForgeCompiled::fault(c, 8, 4, f); return ForgeCompiled::out(x, f); }
w6 = (*(w8 as *mut u64).add(3) as i64);
break 'b2;
}
w6 = 0i64;

}
return w6;
}

unsafe fn f57(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d57(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d57(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;
let mut w15: i64 = 0;
let mut w16: i64 = 0;
let mut w17: i64 = 0;
let mut w18: i64 = 0;
'b1: {
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 24, 0, f); return ForgeCompiled::out(x, f); }
w17 = (*(w5 as *mut u64).add(1) as i64);
if !(w17 != 0i64) { break 'b1; }
return 0;
}
'b3: {
'b2: {
w11 = w6;
if !ForgeCompiled::enter(x, t, f, 22) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(8) = 0;
*f.add(11) = 0;
*f.add(12) = 0;
*f.add(13) = 0;
*f.add(14) = 0;
*f.add(15) = 0;
*f.add(16) = 0;
if w11 == 0i64 { break 'b2; }
w8 = w11;
break 'b3;
}
w12 = ForgeCompiled::allocate(f, 3, (*c.add(7)).d);
w13 = (*ForgeCompiled::constants(t).add(0) as i64);
if w12 == 0 { *f.add(12) = (w12 as u64); *f.add(13) = (w13 as u64); ForgeCompiled::fault(c, 24, 9, f); return ForgeCompiled::out(x, f); }
*(w12 as *mut u64).add(1) = w13 as u64;
w8 = w12;

}
'b4: {
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(8) = (w8 as u64); ForgeCompiled::fault(c, 24, 11, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(3) = w8 as u64;
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(20) = (2i64 as u64); ForgeCompiled::fault(c, 24, 12, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = (2i64 as i32 as i64) as u64;
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 24, 13, f); return ForgeCompiled::out(x, f); }
w17 = (*(w5 as *mut u64).add(5) as i64);
w18 = ((w17 == 0) as i64);
if !(w18 != 0) { break 'b4; }
w14 = ForgeCompiled::allocate(f, 2, (*c.add(16)).d);
if w14 == 0 { *f.add(5) = (w5 as u64); *f.add(14) = (w14 as u64); ForgeCompiled::fault(c, 24, 17, f); return ForgeCompiled::out(x, f); }
*(w14 as *mut u64).add(1) = w5 as u64;
*f.add(14) = (w14 as u64); 
if ForgeCompiled::step(c, 24, 18, f) != c.add(19) { return ForgeCompiled::out(x, f); }
w15 = (*f.add(15) as i64);
w16 = (*((*c.add(19)).table as *mut u64) as i64);
{ let u = ForgeCompiled::callee(c.add(20)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d42 as *const () { let r = d42(x, u, f.add(22), w16, w15); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(22), w16, w15); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(15) = (w15 as u64); *f.add(16) = (w16 as u64); if ForgeCompiled::call(c, 24, 20, f) != c.add(21) { return ForgeCompiled::out(x, f); }
} }

if ForgeCompiled::step(c, 24, 21, f) != c.add(22) { return ForgeCompiled::out(x, f); }

}
{ let u = ForgeCompiled::callee(c.add(22)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d34 as *const () { let r = d34(x, u, f.add(22), w5); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(22), w5); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 24, 22, f) != c.add(23) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f58(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d58(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d58(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 13) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
*f.add(7) = 0;
*f.add(8) = 0;
*f.add(10) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
'b5: {
'b2: {
'b4: {
'b3: {
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 0, f); break 'b1; }
w7 = (*(w5 as *mut u64).add(1) as i64);
{ let u = ForgeCompiled::target(c.add(1), w7 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(13), w7, w5); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b1; }
} else {
*f.add(5) = (w5 as u64); *f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 12, 1, f) != c.add(6) { break 'b1; }
} }
break 'b3;
}
w8 = (*f.add(4) as i64); *f.add(8) = w8 as u64;

if ForgeCompiled::step(c, 12, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
w11 = (*f.add(11) as i64);
if w11 != 0 { break 'b4; }
break 'b5;
}
ForgeCompiled::tick(x, t);
break 'b2;
}
w6 = w8;
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 8, f); return ForgeCompiled::out(x, f); }
w10 = (*(w5 as *mut u64).add(2) as i64);
{ let u = ForgeCompiled::target(c.add(9), w10 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(13), w10, w6); if ForgeCompiled::threw(x) { return 0; }
} else {
*f.add(6) = (w6 as u64); *f.add(10) = (w10 as u64); if ForgeCompiled::call(c, 12, 9, f) != c.add(10) { return ForgeCompiled::out(x, f); }
} }
ForgeCompiled::tick(x, t);

}
return 0;
}
ForgeCompiled::fault(c, 12, 11, f);
return ForgeCompiled::out(x, f);
}

unsafe fn f59(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d59(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d59(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 11) { return 0; }
*f.add(5) = a5 as u64;
*f.add(7) = 0;
*f.add(9) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
w7 = ForgeCompiled::allocate(f, 6, (*c.add(0)).d); *f.add(7) = w7 as u64;
w9 = ForgeCompiled::allocate(f, 5, (*c.add(1)).d);
if w9 == 0 { *f.add(5) = (w5 as u64); *f.add(9) = (w9 as u64); ForgeCompiled::fault(c, 6, 2, f); return ForgeCompiled::out(x, f); }
*(w9 as *mut u64).add(1) = w5 as u64;
if w9 == 0 { *f.add(7) = (w7 as u64); *f.add(9) = (w9 as u64); ForgeCompiled::fault(c, 6, 3, f); return ForgeCompiled::out(x, f); }
*(w9 as *mut u64).add(2) = w7 as u64;
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d58 as *const () { let r = d58(x, u, f.add(11), w9); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(11), w9); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(9) = (w9 as u64); if ForgeCompiled::call(c, 6, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
} }
return w7;
}

unsafe fn f60(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d60(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d60(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 9) { return 0; }
*f.add(6) = 0;
*f.add(7) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
w6 = ForgeCompiled::allocate(f, 3, (*c.add(0)).d);
if w6 == 0 { *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 4, 1, f); return ForgeCompiled::out(x, f); }
*(w6 as *mut u64).add(2) = (w5 as i32 as i64) as u64;
{ let u = ForgeCompiled::callee(c.add(2)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d59 as *const () { let r = d59(x, u, f.add(9), w6); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(9), w6); if ForgeCompiled::threw(x) { return 0; } r };
w7 = ((r as u64) as i64);
} else {
*f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 4, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);
} }
return w7;
}

unsafe fn f61(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d61(x, *f.add(3) as *mut ForgeCallee, f));
}
unsafe fn d61(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 8) { return 0; }
*f.add(5) = 0;
*f.add(6) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = 0;
let mut w6: i64 = 0;
w5 = ForgeCompiled::allocate(f, 4, (*c.add(0)).d);
{ let u = ForgeCompiled::callee(c.add(1)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d59 as *const () { let r = d59(x, u, f.add(8), w5); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(8), w5); if ForgeCompiled::threw(x) { return 0; } r };
w6 = ((r as u64) as i64);
} else {
*f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 3, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w6 = (*f.add(6) as i64);
} }
return w6;
}

unsafe fn f62(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d62(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d62(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w6: i64 = a6;
let mut w7: i64 = 0;
w7 = (w6.wrapping_mul(w6) as i32 as i64);
return w7;
}

unsafe fn f63(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d63(x, *f.add(3) as *mut ForgeCallee, f));
}
unsafe fn d63(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 61) { return 0; }
*f.add(6) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
*f.add(11) = 0;
*f.add(12) = 0;
*f.add(14) = 0;
*f.add(15) = 0;
*f.add(16) = 0;
*f.add(17) = 0;
*f.add(18) = 0;
*f.add(20) = 0;
*f.add(21) = 0;
*f.add(22) = 0;
*f.add(23) = 0;
*f.add(24) = 0;
*f.add(26) = 0;
*f.add(27) = 0;
*f.add(28) = 0;
*f.add(29) = 0;
*f.add(30) = 0;
*f.add(31) = 0;
*f.add(32) = 0;
*f.add(33) = 0;
*f.add(34) = 0;
*f.add(35) = 0;
*f.add(36) = 0;
*f.add(37) = 0;
*f.add(38) = 0;
*f.add(39) = 0;
*f.add(40) = 0;
*f.add(41) = 0;
*f.add(42) = 0;
*f.add(43) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = 0;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w14: i64 = 0;
let mut w15: i64 = 0;
let mut w16: i64 = 0;
let mut w17: i64 = 0;
let mut w18: i64 = 0;
let mut w20: i64 = 0;
let mut w21: i64 = 0;
let mut w22: i64 = 0;
let mut w23: i64 = 0;
let mut w24: i64 = 0;
let mut w26: i64 = 0;
let mut w27: i64 = 0;
let mut w28: i64 = 0;
let mut w29: i64 = 0;
let mut w30: i64 = 0;
let mut w31: i64 = 0;
let mut w32: i64 = 0;
let mut w33: i64 = 0;
let mut w34: i64 = 0;
let mut w35: i64 = 0;
let mut w36: i64 = 0;
let mut w37: i64 = 0;
let mut w38: i64 = 0;
let mut w39: i64 = 0;
let mut w40: i64 = 0;
let mut w41: i64 = 0;
let mut w42: i64 = 0;
let mut w43: i64 = 0;
let mut w44: i64 = 0;
let mut w45: f64 = 0.0;
let mut w46: f64 = 0.0;
let mut w47: f64 = 0.0;
*((*c.add(0)).table as *mut u64) = (0i64 as i32 as i64) as u64;
if (2i64 as u64) > i32::MAX as u64 { *f.add(49) = (2i64 as u64); ForgeCompiled::fault(c, 68, 1, f); return ForgeCompiled::out(x, f); }
w9 = ForgeCompiled::allocate_array(f, 2i64, 8, (*c.add(1)).d); *f.add(9) = w9 as u64;
w10 = ForgeCompiled::allocate(f, 2, (*c.add(2)).d);
if w10 == 0 { *f.add(10) = (w10 as u64); *f.add(50) = (4611686018427387904i64 as u64); ForgeCompiled::fault(c, 68, 3, f); return ForgeCompiled::out(x, f); }
*(w10 as *mut u64).add(1) = 4611686018427387904i64 as u64;
{ let a = w9 as *mut u64; let at = 0i64;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(9) = (w9 as u64); *f.add(10) = (w10 as u64); *f.add(48) = (0i64 as u64); ForgeCompiled::fault(c, 68, 4, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
*(a.add(2) as *mut i64).add(at) = w10 as i64;
}
w11 = ForgeCompiled::allocate(f, 2, (*c.add(5)).d);
if w11 == 0 { *f.add(11) = (w11 as u64); *f.add(51) = (4625196817309499392i64 as u64); ForgeCompiled::fault(c, 68, 6, f); return ForgeCompiled::out(x, f); }
*(w11 as *mut u64).add(1) = 4625196817309499392i64 as u64;
{ let a = w9 as *mut u64; let at = 1i64;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(9) = (w9 as u64); *f.add(11) = (w11 as u64); *f.add(52) = (1i64 as u64); ForgeCompiled::fault(c, 68, 7, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
*(a.add(2) as *mut i64).add(at) = w11 as i64;
}
*((*c.add(8)).table as *mut u64) = w9 as u64;
*((*c.add(9)).table as *mut u64) = 0i64 as u64;
w12 = (*((*c.add(10)).table as *mut u64) as i64); *f.add(12) = w12 as u64;
w5 = (0i64 as i32 as i64);

'b2: {
'l1: loop {
if w12 == 0 { *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 68, 12, f); return ForgeCompiled::out(x, f); }
w44 = (*(w12 as *mut i64).add(1));
if !(w5 < w44) { break 'b2; }
{ let a = w12 as *mut u64; let at = w5;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(5) = (w5 as u64); *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 68, 14, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
w6 = (*(a.add(2) as *mut i64).add(at) as i64);
}
w45 = f64::from_bits(*((*c.add(15)).table as *mut u64));
{ let u = ForgeCompiled::target(c.add(16), w6 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(61), w6); if ForgeCompiled::threw(x) { return 0; }
w46 = f64::from_bits((r as u64));
} else {
*f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 68, 16, f) != c.add(17) { return ForgeCompiled::out(x, f); }
w46 = f64::from_bits(*f.add(46));
} }
w47 = (w45 + w46);
*((*c.add(18)).table as *mut u64) = w47.to_bits();
w5 = (w5.wrapping_add(1i64) as i32 as i64);
ForgeCompiled::tick(x, t);
continue 'l1;
}
}
'b4: {
w14 = (*ForgeCompiled::constants(t).add(5) as i64); *f.add(14) = w14 as u64;
{ let u = ForgeCompiled::callee(c.add(22)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d25 as *const () { let r = d25(x, u, f.add(61), 15i64); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(61), 15i64); if ForgeCompiled::threw(x) { return 0; } r };
w44 = ((r as u64) as i64);
} else {
*f.add(54) = (15i64 as u64); if ForgeCompiled::call(c, 68, 22, f) != c.add(23) { return ForgeCompiled::out(x, f); }
w44 = (*f.add(44) as i64);
} }
w15 = (*ForgeCompiled::constants(t).add(7) as i64);
*f.add(15) = (w15 as u64); *f.add(44) = (w44 as u64); 
if ForgeCompiled::step(c, 68, 24, f) != c.add(25) { return ForgeCompiled::out(x, f); }
w16 = (*f.add(16) as i64);
w45 = f64::from_bits(*((*c.add(25)).table as *mut u64));
*f.add(45) = ((w45.to_bits() as i64) as u64); 
if ForgeCompiled::step(c, 68, 26, f) != c.add(27) { return ForgeCompiled::out(x, f); }
w17 = (*f.add(17) as i64);

if ForgeCompiled::step(c, 68, 27, f) != c.add(28) { return ForgeCompiled::out(x, f); }
w18 = (*f.add(18) as i64);
*((*c.add(28)).table as *mut u64) = w18 as u64;
w7 = (1i64 as i32 as i64);
if !(w7 < 6i64) { break 'b4; }

'l3: loop {
w20 = (*((*c.add(31)).table as *mut u64) as i64); *f.add(20) = w20 as u64;
w21 = (*ForgeCompiled::constants(t).add(7) as i64); *f.add(21) = w21 as u64;
{ let u = ForgeCompiled::callee(c.add(33)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d28 as *const () { let r = d28(x, u, f.add(61), w7); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(61), w7); if ForgeCompiled::threw(x) { return 0; } r };
w22 = ((r as u64) as i64);
} else {
*f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 68, 33, f) != c.add(34) { return ForgeCompiled::out(x, f); }
w22 = (*f.add(22) as i64);
} }
*f.add(22) = (w22 as u64); 
if ForgeCompiled::step(c, 68, 34, f) != c.add(35) { return ForgeCompiled::out(x, f); }
w23 = (*f.add(23) as i64);
*((*c.add(35)).table as *mut u64) = w23 as u64;
w7 = (w7.wrapping_add(1i64) as i32 as i64);
ForgeCompiled::tick(x, t);
if w7 < 6i64 { continue 'l3; }
break 'b4;
}
}
'b6: {
w24 = ForgeCompiled::allocate(f, 3, (*c.add(38)).d); *f.add(24) = w24 as u64;
{ let u = ForgeCompiled::callee(c.add(39)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d4 as *const () { let r = d4(x, u, f.add(61), w24); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(61), w24); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(24) = (w24 as u64); if ForgeCompiled::call(c, 68, 39, f) != c.add(40) { return ForgeCompiled::out(x, f); }
} }
*((*c.add(40)).table as *mut u64) = w24 as u64;
w8 = (0i64 as i32 as i64);
if !(w8 < 40i64) { break 'b6; }

'l5: loop {
w26 = (*((*c.add(43)).table as *mut u64) as i64); *f.add(26) = w26 as u64;
w27 = (*ForgeCompiled::constants(t).add(8) as i64);
*f.add(8) = (w8 as u64); *f.add(27) = (w27 as u64); 
if ForgeCompiled::step(c, 68, 45, f) != c.add(46) { return ForgeCompiled::out(x, f); }
w28 = (*f.add(28) as i64);
{ let u = ForgeCompiled::callee(c.add(46)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d42 as *const () { let r = d42(x, u, f.add(61), w26, w28); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(61), w26, w28); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(26) = (w26 as u64); *f.add(28) = (w28 as u64); if ForgeCompiled::call(c, 68, 46, f) != c.add(47) { return ForgeCompiled::out(x, f); }
} }
w8 = (w8.wrapping_add(1i64) as i32 as i64);
ForgeCompiled::tick(x, t);
if w8 < 40i64 { continue 'l5; }
break 'b6;
}
}
w29 = (*((*c.add(49)).table as *mut u64) as i64); *f.add(29) = w29 as u64;
w30 = (*ForgeCompiled::constants(t).add(7) as i64);
w44 = (*((*c.add(51)).table as *mut u64) as i64);
w31 = (*ForgeCompiled::constants(t).add(7) as i64);
*f.add(30) = (w30 as u64); *f.add(31) = (w31 as u64); *f.add(44) = (w44 as u64); 
if ForgeCompiled::step(c, 68, 53, f) != c.add(54) { return ForgeCompiled::out(x, f); }
w32 = (*f.add(32) as i64);
w33 = (*((*c.add(54)).table as *mut u64) as i64);
{ let u = ForgeCompiled::callee(c.add(55)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d12 as *const () { let r = d12(x, u, f.add(61), w33, 39i64); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(61), w33, 39i64); if ForgeCompiled::threw(x) { return 0; } r };
w34 = ((r as u64) as i64);
} else {
*f.add(33) = (w33 as u64); *f.add(57) = (39i64 as u64); if ForgeCompiled::call(c, 68, 55, f) != c.add(56) { return ForgeCompiled::out(x, f); }
w34 = (*f.add(34) as i64);
} }
w35 = (*ForgeCompiled::constants(t).add(7) as i64);
*f.add(34) = (w34 as u64); *f.add(35) = (w35 as u64); 
if ForgeCompiled::step(c, 68, 57, f) != c.add(58) { return ForgeCompiled::out(x, f); }
w36 = (*f.add(36) as i64);
w37 = ForgeCompiled::allocate(f, 1, (*c.add(58)).d);
*f.add(37) = (w37 as u64); 
if ForgeCompiled::step(c, 68, 59, f) != c.add(60) { return ForgeCompiled::out(x, f); }
w38 = (*f.add(38) as i64);
{ let u = ForgeCompiled::callee(c.add(60)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d29 as *const () { let r = d29(x, u, f.add(61), w38, 10i64); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(61), w38, 10i64); if ForgeCompiled::threw(x) { return 0; } r };
w44 = ((r as u64) as i64);
} else {
*f.add(38) = (w38 as u64); *f.add(58) = (10i64 as u64); if ForgeCompiled::call(c, 68, 60, f) != c.add(61) { return ForgeCompiled::out(x, f); }
w44 = (*f.add(44) as i64);
} }
w39 = (*ForgeCompiled::constants(t).add(7) as i64);
w40 = (*ForgeCompiled::constants(t).add(7) as i64);
w41 = (*ForgeCompiled::constants(t).add(7) as i64);
*f.add(39) = (w39 as u64); *f.add(40) = (w40 as u64); *f.add(41) = (w41 as u64); *f.add(44) = (w44 as u64); *f.add(49) = (2i64 as u64); *f.add(59) = ((-1i64) as u64); 
if ForgeCompiled::step(c, 68, 64, f) != c.add(65) { return ForgeCompiled::out(x, f); }
w42 = (*f.add(42) as i64);
*((*c.add(65)).table as *mut u64) = w42 as u64;
{ let u = ForgeCompiled::callee(c.add(66)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d61 as *const () { let r = d61(x, u, f.add(61)); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64>(p)(x, u, f.add(61)); if ForgeCompiled::threw(x) { return 0; } r };
w43 = ((r as u64) as i64);
} else {
if ForgeCompiled::call(c, 68, 66, f) != c.add(67) { return ForgeCompiled::out(x, f); }
w43 = (*f.add(43) as i64);
} }
return w43;
}

unsafe fn f64(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d64(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d64(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 3, 0, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(2) as i64);
{ let u = ForgeCompiled::target(c.add(1), w9 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f, w9, w6); if ForgeCompiled::threw(x) { return 0; }
} else {
ForgeCompiled::frame(x, t, f); *f.add(6) = (w6 as u64); *f.add(9) = (w9 as u64); if ForgeCompiled::call(c, 3, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f65(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d65(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d65(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
{ let u = ForgeCompiled::callee(c.add(0)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d12 as *const () { let r = d12(x, u, f, w5, w6); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f, w5, w6); if ForgeCompiled::threw(x) { return 0; } r };
w7 = ((r as u64) as i64);
} else {
ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 2, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);
} }
return w7;
}

unsafe fn f66(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d66(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d66(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (0i64 as u64); ForgeCompiled::fault(c, 3, 0, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = (0i64 as i32 as i64) as u64;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (0i64 as u64); ForgeCompiled::fault(c, 3, 1, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(5) = (0i64 as u8 as i64) as u64;
return 0;
}

unsafe fn f67(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d67(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64, *f.add(7) as i64));
}
unsafe fn d67(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64, a7: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = a7;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 3, 0, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = w6 as u64;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(7) = (w7 as u64); ForgeCompiled::fault(c, 3, 1, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = w7 as u64;
return 0;
}

unsafe fn f68(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d68(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d68(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 10) { return 0; }
*f.add(5) = a5 as u64;
*f.add(8) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
w8 = (*((*c.add(0)).table as *mut u64) as i64);
{ let u = ForgeCompiled::callee(c.add(1)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d42 as *const () { let r = d42(x, u, f.add(10), w8, w5); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(10), w8, w5); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(5) = (w5 as u64); *f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 4, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
} }

if ForgeCompiled::step(c, 4, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
return 0;
}

unsafe fn f69(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d69(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d69(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 24) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(9) = 0;
*f.add(16) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w14: i64 = 0;
let mut w16: i64 = 0;
let mut w20: i64 = 0;
w14 = (*((*c.add(0)).table as *mut u64) as i64);
w8 = (0i64 as i32 as i64);

'b7: {
'b2: {
'l1: loop {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 22, 2, f); return ForgeCompiled::out(x, f); }
w20 = (*(w5 as *mut u64).add(2) as i64);
if !(w8 < w20) { break 'b2; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 22, 4, f); return ForgeCompiled::out(x, f); }
w16 = (*(w5 as *mut u64).add(1) as i64);
{ let a = w16 as *mut u64; let at = w8;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(8) = (w8 as u64); *f.add(16) = (w16 as u64); ForgeCompiled::fault(c, 22, 5, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
w9 = (*(a.add(2) as *mut i64).add(at) as i64); *f.add(9) = w9 as u64;
}
if w9 == w6 { break 'b7; }

'b5: {
'b4: {
w12 = (w14 as u8 as i64);
if w14 != 0 { break 'b4; }
break 'b5;
}
w12 = ((w9 != 0i64) as i64);

}
'b6: {
w20 = w12;
w11 = (w20 as u8 as i64);
if !(w20 != 0) { break 'b6; }
if ForgeCompiled::overrides(c.add(15), w9) {
*f.add(11) = (w11 as u64); 
{ let n = ForgeCompiled::step(c, 22, 15, f);
if n == c.add(17) {
w11 = (*f.add(11) as i64);
break 'b6; }
if n != c.add(16) { return ForgeCompiled::out(x, f); } }
}
w11 = ForgeCompiled::same_value(w9, w6);

}
'b8: {
w10 = (w11 as u8 as i64);
ForgeCompiled::tick(x, t);
if !(w10 != 0) { break 'b8; }
break 'b7;
}
w8 = (w8.wrapping_add(1i64) as i32 as i64);
ForgeCompiled::tick(x, t);
continue 'l1;
}
}
return (-1i64);
}
return w8;
}

unsafe fn f70(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d70(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d70(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 14) { return 0; }
*f.add(5) = a5 as u64;
*f.add(10) = 0;
*f.add(11) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut turns = 0i32;
'b2: {
'b1: {
if w6 < 0i64 { break 'b1; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 18, 1, f); return ForgeCompiled::out(x, f); }
w12 = (*(w5 as *mut u64).add(2) as i64);
if !(w6 >= w12) { break 'b2; }

}
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 18, 3, f); return ForgeCompiled::out(x, f); }
w12 = (*(w5 as *mut u64).add(2) as i64);
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d11 as *const () { let r = d11(x, u, f.add(14), w6, w12); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(14), w6, w12); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(6) = (w6 as u64); *f.add(12) = (w12 as u64); if ForgeCompiled::call(c, 18, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
} }

}
w7 = (w6 as i32 as i64);

'b4: {
'l3: loop {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 18, 6, f); return ForgeCompiled::out(x, f); }
w9 = (*(w5 as *mut u64).add(2) as i64);
w12 = (w9.wrapping_sub(1i64) as i32 as i64);
if !(w7 < w12) { break 'b4; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 18, 9, f); return ForgeCompiled::out(x, f); }
w10 = (*(w5 as *mut u64).add(1) as i64);
w12 = (w7.wrapping_add(1i64) as i32 as i64);
{ let a = w10 as *mut u64; let at = w12;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(10) = (w10 as u64); *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 18, 11, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
w11 = (*(a.add(2) as *mut i64).add(at) as i64);
}
{ let a = w10 as *mut u64; let at = w7;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(7) = (w7 as u64); *f.add(10) = (w10 as u64); *f.add(11) = (w11 as u64); ForgeCompiled::fault(c, 18, 12, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
*(a.add(2) as *mut i64).add(at) = w11 as i64;
}
w7 = (w7.wrapping_add(1i64) as i32 as i64);
turns += 1; if turns == 1024 { turns = 0; ForgeCompiled::charge(x, t, 1024); }
continue 'l3;
}
}
w12 = (w9.wrapping_sub(1i64) as i32 as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 18, 16, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = (w12 as i32 as i64) as u64;
return 0;
}

unsafe fn f71(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d71(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d71(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 13) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
'b1: {
{ let u = ForgeCompiled::callee(c.add(0)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d69 as *const () { let r = d69(x, u, f.add(13), w5, w6); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(13), w5, w6); if ForgeCompiled::threw(x) { return 0; } r };
w9 = ((r as u64) as i64);
} else {
*f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 5, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w9 = (*f.add(9) as i64);
} }
if !(w9 < 0i64) { break 'b1; }
return 0i64;
}
{ let u = ForgeCompiled::callee(c.add(3)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d70 as *const () { let r = d70(x, u, f.add(13), w5, w9); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(13), w5, w9); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(5) = (w5 as u64); *f.add(9) = (w9 as u64); if ForgeCompiled::call(c, 5, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
} }
return 1i64;
}

unsafe fn f72(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d72(x, *f.add(3) as *mut ForgeCallee, f));
}
unsafe fn d72(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 63) { return 0; }
*f.add(6) = 0;
*f.add(7) = 0;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
*f.add(11) = 0;
*f.add(12) = 0;
*f.add(13) = 0;
*f.add(14) = 0;
*f.add(16) = 0;
*f.add(19) = 0;
*f.add(20) = 0;
*f.add(24) = 0;
*f.add(25) = 0;
*f.add(26) = 0;
*f.add(27) = 0;
*f.add(28) = 0;
*f.add(30) = 0;
*f.add(31) = 0;
*f.add(32) = 0;
*f.add(34) = 0;
*f.add(35) = 0;
*f.add(36) = 0;
*f.add(37) = 0;
*f.add(39) = 0;
*f.add(41) = 0;
*f.add(42) = 0;
*f.add(43) = 0;
*f.add(45) = 0;
*f.add(47) = 0;
*f.add(49) = 0;
*f.add(50) = 0;
*f.add(52) = 0;
*f.add(53) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = 0;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;
let mut w15: i64 = 0;
let mut w16: i64 = 0;
let mut w17: i64 = 0;
let mut w18: i64 = 0;
let mut w19: i64 = 0;
let mut w20: i64 = 0;
let mut w21: i64 = 0;
let mut w22: i64 = 0;
let mut w24: i64 = 0;
let mut w25: i64 = 0;
let mut w26: i64 = 0;
let mut w27: i64 = 0;
let mut w28: i64 = 0;
let mut w29: i64 = 0;
let mut w30: i64 = 0;
let mut w31: i64 = 0;
let mut w32: i64 = 0;
let mut w34: i64 = 0;
let mut w35: i64 = 0;
let mut w36: i64 = 0;
let mut w37: i64 = 0;
let mut w39: i64 = 0;
let mut w41: i64 = 0;
let mut w42: i64 = 0;
let mut w43: i64 = 0;
let mut w45: i64 = 0;
let mut w46: i64 = 0;
let mut w47: i64 = 0;
let mut w49: i64 = 0;
let mut w50: i64 = 0;
let mut w51: i64 = 0;
let mut w52: i64 = 0;
let mut w53: i64 = 0;
let mut w56: i64 = 0;
let mut w57: i64 = 0;
{ let u = ForgeCompiled::callee(c.add(0)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d15 as *const () { let r = d15(x, u, f.add(63)); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64>(p)(x, u, f.add(63)); if ForgeCompiled::threw(x) { return 0; } r };
} else {
if ForgeCompiled::call(c, 130, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
} }

if ForgeCompiled::step(c, 130, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w5 = (*f.add(5) as i64);
w24 = ForgeCompiled::allocate(f, 3, (*c.add(2)).d); *f.add(24) = w24 as u64;
{ let u = ForgeCompiled::callee(c.add(3)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d4 as *const () { let r = d4(x, u, f.add(63), w24); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w24); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(24) = (w24 as u64); if ForgeCompiled::call(c, 130, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
} }
w6 = w24; *f.add(6) = w6 as u64;
w25 = (*((*c.add(5)).table as *mut u64) as i64);
{ let u = ForgeCompiled::callee(c.add(6)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d5 as *const () { let r = d5(x, u, f.add(63), w25); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w25); if ForgeCompiled::threw(x) { return 0; } r };
w7 = ((r as u64) as i64); *f.add(7) = w7 as u64;
} else {
*f.add(25) = (w25 as u64); if ForgeCompiled::call(c, 130, 6, f) != c.add(7) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);
} }

'b7: {
'b3: {
'b2: {
'l1: loop {
'b4: {
{ let u = ForgeCompiled::target(c.add(7), w7 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w7); if ForgeCompiled::threw(x) { return 0; }
w56 = ((r as u64) as i64);
} else {
*f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 130, 7, f) != c.add(8) { return ForgeCompiled::out(x, f); }
w56 = (*f.add(56) as i64);
} }
if !(w56 != 0) { break 'b2; }
{ let u = ForgeCompiled::target(c.add(9), w7 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w7); if ForgeCompiled::threw(x) { return 0; }
w8 = ((r as u64) as i64); *f.add(8) = w8 as u64;
} else {
*f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 130, 9, f) != c.add(10) { return ForgeCompiled::out(x, f); }
w8 = (*f.add(8) as i64);
} }
if w8 == 0 { *f.add(8) = (w8 as u64); ForgeCompiled::fault(c, 130, 10, f); break 'b3; }
w56 = (*(w8 as *mut u64).add(3) as i64);
ForgeCompiled::tick(x, t);
if w56 <= w5 { break 'b4; }
continue 'l1;
}
{ let u = ForgeCompiled::callee(c.add(17)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d42 as *const () { let r = d42(x, u, f.add(63), w6, w8); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b3; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(63), w6, w8); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b3; } r };
} else {
*f.add(6) = (w6 as u64); *f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 130, 17, f) != c.add(18) { break 'b3; }
} }
ForgeCompiled::tick(x, t);
continue 'l1;
}
}
{ let u = ForgeCompiled::callee(c.add(12)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d5 as *const () { let r = d5(x, u, f.add(63), w6); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w6); if ForgeCompiled::threw(x) { return 0; } r };
w9 = ((r as u64) as i64); *f.add(9) = w9 as u64;
} else {
*f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 130, 12, f) != c.add(13) { return ForgeCompiled::out(x, f); }
w9 = (*f.add(9) as i64);
} }
break 'b7;
}
'b6: {
'b5: {
w26 = (*f.add(4) as i64);

if ForgeCompiled::step(c, 130, 15, f) != c.add(16) { break 'b5; }
break 'b6;
}
w27 = (*f.add(4) as i64);

}
ForgeCompiled::fault(c, 130, 20, f);
return ForgeCompiled::out(x, f);
}
'b38: {
'b37: {
'b36: {
'b24: {
'b28: {
'b22: {
'b21: {
'b9: {
'b16: {
'b8: {
'l7: loop {
{ let u = ForgeCompiled::target(c.add(21), w9 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w9); if ForgeCompiled::threw(x) { return 0; }
w56 = ((r as u64) as i64);
} else {
*f.add(9) = (w9 as u64); if ForgeCompiled::call(c, 130, 21, f) != c.add(22) { return ForgeCompiled::out(x, f); }
w56 = (*f.add(56) as i64);
} }
if !(w56 != 0) { break 'b8; }
{ let u = ForgeCompiled::target(c.add(23), w9 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w9); if ForgeCompiled::threw(x) { return 0; }
w10 = ((r as u64) as i64); *f.add(10) = w10 as u64;
} else {
*f.add(9) = (w9 as u64); if ForgeCompiled::call(c, 130, 23, f) != c.add(24) { return ForgeCompiled::out(x, f); }
w10 = (*f.add(10) as i64);
} }
w28 = (*((*c.add(24)).table as *mut u64) as i64);
{ let u = ForgeCompiled::callee(c.add(25)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d69 as *const () { let r = d69(x, u, f.add(63), w28, w10); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(63), w28, w10); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; } r };
w29 = ((r as u64) as i64);
} else {
*f.add(10) = (w10 as u64); *f.add(28) = (w28 as u64); if ForgeCompiled::call(c, 130, 25, f) != c.add(32) { break 'b9; }
w29 = (*f.add(29) as i64);
} }

'b12: {
'b11: {
ForgeCompiled::tick(x, t);
if w29 < 0i64 { continue 'l7; }
if w10 == 0 { *f.add(10) = (w10 as u64); ForgeCompiled::fault(c, 130, 33, f); break 'b9; }
w56 = (*(w10 as *mut u64).add(5) as i64);
if !(w56 != 0) { break 'b11; }
if w10 == 0 { *f.add(10) = (w10 as u64); ForgeCompiled::fault(c, 130, 35, f); break 'b9; }
w56 = (*(w10 as *mut u64).add(4) as i64);
w57 = w56;
w56 = w5.wrapping_add(w57);
if w10 == 0 { *f.add(10) = (w10 as u64); *f.add(56) = (w56 as u64); ForgeCompiled::fault(c, 130, 38, f); break 'b9; }
*(w10 as *mut u64).add(3) = w56 as u64;
break 'b12;
}
w30 = (*((*c.add(40)).table as *mut u64) as i64);
{ let u = ForgeCompiled::callee(c.add(41)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d71 as *const () { let r = d71(x, u, f.add(63), w30, w10); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(63), w30, w10); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; } r };
w56 = ((r as u64) as i64);
} else {
*f.add(10) = (w10 as u64); *f.add(30) = (w30 as u64); if ForgeCompiled::call(c, 130, 41, f) != c.add(45) { break 'b9; }
w56 = (*f.add(56) as i64);
} }

ForgeCompiled::tick(x, t);

}
'b18: {
'b14: {
if w10 == 0 { *f.add(10) = (w10 as u64); ForgeCompiled::fault(c, 130, 42, f); break 'b14; }
w31 = (*(w10 as *mut u64).add(2) as i64);
{ let u = ForgeCompiled::delegated(w31 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if *(w31 as *mut i64).add(1) != 0 { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), *(w31 as *mut i64).add(1)) } else { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64>(p)(x, u, f.add(63)) }; if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b14; }
} else {
*f.add(31) = (w31 as u64); if ForgeCompiled::call(c, 130, 43, f) != c.add(44) { break 'b14; }
} }
{ let u = ForgeCompiled::callee(c.add(44)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d15 as *const () { let r = d15(x, u, f.add(63)); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64>(p)(x, u, f.add(63)); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; } r };
} else {
if ForgeCompiled::call(c, 130, 44, f) != c.add(56) { break 'b9; }
} }
break 'b18;
}
'b15: {
w32 = (*f.add(4) as i64); *f.add(32) = w32 as u64;

if ForgeCompiled::step(c, 130, 47, f) != c.add(48) { break 'b9; }
w56 = (*f.add(56) as i64);
if w56 != 0 { break 'b15; }
break 'b16;
}
w11 = w32;
{ let u = ForgeCompiled::callee(c.add(51)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d3 as *const () { let r = d3(x, u, f.add(63), w11); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w11); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; } r };
} else {
*f.add(11) = (w11 as u64); if ForgeCompiled::call(c, 130, 51, f) != c.add(54) { break 'b9; }
} }

ForgeCompiled::tick(x, t);
{ let u = ForgeCompiled::callee(c.add(55)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d15 as *const () { let r = d15(x, u, f.add(63)); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64>(p)(x, u, f.add(63)); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b9; } r };
} else {
if ForgeCompiled::call(c, 130, 55, f) != c.add(56) { break 'b9; }
} }

}
ForgeCompiled::tick(x, t);
continue 'l7;
}
}
w36 = (*((*c.add(26)).table as *mut u64) as i64);
if w36 == 0 { *f.add(36) = (w36 as u64); ForgeCompiled::fault(c, 130, 27, f); return ForgeCompiled::out(x, f); }
w56 = (*(w36 as *mut u64).add(2) as i64);
if w56 > 0i64 { break 'b21; }
break 'b22;
}
ForgeCompiled::tick(x, t);
*f.add(32) = (w32 as u64); ForgeCompiled::fault(c, 130, 53, f);
break 'b9;
}
'b20: {
'b19: {
w34 = (*f.add(4) as i64);

if ForgeCompiled::step(c, 130, 30, f) != c.add(31) { break 'b19; }
break 'b20;
}
w35 = (*f.add(4) as i64);

}
ForgeCompiled::fault(c, 130, 58, f);
return ForgeCompiled::out(x, f);
}
w12 = (*((*c.add(59)).table as *mut u64) as i64); *f.add(12) = w12 as u64;
w37 = ForgeCompiled::allocate(f, 3, (*c.add(60)).d); *f.add(37) = w37 as u64;
{ let u = ForgeCompiled::callee(c.add(61)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d4 as *const () { let r = d4(x, u, f.add(63), w37); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w37); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(37) = (w37 as u64); if ForgeCompiled::call(c, 130, 61, f) != c.add(62) { return ForgeCompiled::out(x, f); }
} }
*((*c.add(62)).table as *mut u64) = w37 as u64;
{ let u = ForgeCompiled::callee(c.add(63)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d5 as *const () { let r = d5(x, u, f.add(63), w12); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w12); if ForgeCompiled::threw(x) { return 0; } r };
w13 = ((r as u64) as i64); *f.add(13) = w13 as u64;
} else {
*f.add(12) = (w12 as u64); if ForgeCompiled::call(c, 130, 63, f) != c.add(64) { return ForgeCompiled::out(x, f); }
w13 = (*f.add(13) as i64);
} }

'l23: loop {
'b26: {
'b25: {
{ let u = ForgeCompiled::target(c.add(68), w13 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w13); if ForgeCompiled::threw(x) { return 0; }
w56 = ((r as u64) as i64);
} else {
*f.add(13) = (w13 as u64); if ForgeCompiled::call(c, 130, 68, f) != c.add(69) { return ForgeCompiled::out(x, f); }
w56 = (*f.add(56) as i64);
} }
ForgeCompiled::tick(x, t);
if !(w56 != 0) { break 'b22; }
{ let u = ForgeCompiled::target(c.add(70), w13 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w13); if ForgeCompiled::threw(x) { return 0; }
w14 = ((r as u64) as i64); *f.add(14) = w14 as u64;
} else {
*f.add(13) = (w13 as u64); if ForgeCompiled::call(c, 130, 70, f) != c.add(71) { return ForgeCompiled::out(x, f); }
w14 = (*f.add(14) as i64);
} }
w15 = (1i64 as u8 as i64);
{ let u = ForgeCompiled::delegated(w14 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if *(w14 as *mut i64).add(1) != 0 { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), *(w14 as *mut i64).add(1)) } else { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64>(p)(x, u, f.add(63)) }; if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b25; }
w15 = (((r as u64) as i64) as u8 as i64);
} else {
*f.add(14) = (w14 as u64); if ForgeCompiled::call(c, 130, 72, f) != c.add(73) { break 'b25; }
w15 = (*f.add(15) as i64);
} }
break 'b26;
}
'b27: {
w39 = (*f.add(4) as i64); *f.add(39) = w39 as u64;

if ForgeCompiled::step(c, 130, 78, f) != c.add(79) { break 'b24; }
w56 = (*f.add(56) as i64);
if w56 != 0 { break 'b27; }
break 'b28;
}
w16 = w39;
{ let u = ForgeCompiled::callee(c.add(83)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d3 as *const () { let r = d3(x, u, f.add(63), w16); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b24; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w16); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b24; } r };
} else {
*f.add(16) = (w16 as u64); if ForgeCompiled::call(c, 130, 83, f) != c.add(86) { break 'b24; }
} }

ForgeCompiled::tick(x, t);

}
'b33: {
'b32: {
'b31: {
'b30: {
w56 = ((w15 == 0) as i64);
if w56 != 0 { break 'b30; }
break 'b31;
}
w41 = (*((*c.add(87)).table as *mut u64) as i64);
{ let u = ForgeCompiled::callee(c.add(88)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d42 as *const () { let r = d42(x, u, f.add(63), w41, w14); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b24; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(63), w41, w14); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b24; } r };
} else {
*f.add(14) = (w14 as u64); *f.add(41) = (w41 as u64); if ForgeCompiled::call(c, 130, 88, f) != c.add(90) { break 'b24; }
} }
break 'b32;
}
{ let u = ForgeCompiled::callee(c.add(89)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d15 as *const () { let r = d15(x, u, f.add(63)); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b24; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64>(p)(x, u, f.add(63)); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b24; } r };
} else {
if ForgeCompiled::call(c, 130, 89, f) != c.add(92) { break 'b24; }
} }
break 'b33;
}
ForgeCompiled::tick(x, t);
{ let u = ForgeCompiled::callee(c.add(91)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d15 as *const () { let r = d15(x, u, f.add(63)); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b24; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64>(p)(x, u, f.add(63)); if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b24; } r };
} else {
if ForgeCompiled::call(c, 130, 91, f) != c.add(92) { break 'b24; }
} }

}
ForgeCompiled::tick(x, t);
continue 'l23;
}
}
w45 = (*((*c.add(65)).table as *mut u64) as i64);
if w45 == 0 { *f.add(45) = (w45 as u64); ForgeCompiled::fault(c, 130, 66, f); return ForgeCompiled::out(x, f); }
w56 = (*(w45 as *mut u64).add(2) as i64);
if w56 > 0i64 { break 'b36; }
break 'b37;
}
ForgeCompiled::tick(x, t);
*f.add(39) = (w39 as u64); ForgeCompiled::fault(c, 130, 85, f);
break 'b24;
}
'b35: {
'b34: {
w42 = (*f.add(4) as i64);

if ForgeCompiled::step(c, 130, 75, f) != c.add(76) { break 'b34; }
break 'b35;
}
w43 = (*f.add(4) as i64);

}
ForgeCompiled::fault(c, 130, 94, f);
return ForgeCompiled::out(x, f);
}
w17 = (5i64 as i32 as i64);
break 'b38;
}
w17 = ((-1i64) as i32 as i64);

}
'b39: {
w46 = w17;
w47 = (*((*c.add(99)).table as *mut u64) as i64);
if w47 == 0 { *f.add(47) = (w47 as u64); ForgeCompiled::fault(c, 130, 100, f); return ForgeCompiled::out(x, f); }
w56 = (*(w47 as *mut u64).add(2) as i64);
if !(w56 == 0i64) { break 'b39; }
return w46;
}
{ let u = ForgeCompiled::callee(c.add(103)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d12 as *const () { let r = d12(x, u, f.add(63), w47, 0i64); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(63), w47, 0i64); if ForgeCompiled::threw(x) { return 0; } r };
w49 = ((r as u64) as i64);
} else {
*f.add(47) = (w47 as u64); *f.add(61) = (0i64 as u64); if ForgeCompiled::call(c, 130, 103, f) != c.add(104) { return ForgeCompiled::out(x, f); }
w49 = (*f.add(49) as i64);
} }
if w49 == 0 { *f.add(49) = (w49 as u64); ForgeCompiled::fault(c, 130, 104, f); return ForgeCompiled::out(x, f); }
w18 = (*(w49 as *mut u64).add(3) as i64);
w50 = (*((*c.add(105)).table as *mut u64) as i64);
{ let u = ForgeCompiled::callee(c.add(106)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d5 as *const () { let r = d5(x, u, f.add(63), w50); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w50); if ForgeCompiled::threw(x) { return 0; } r };
w19 = ((r as u64) as i64); *f.add(19) = w19 as u64;
} else {
*f.add(50) = (w50 as u64); if ForgeCompiled::call(c, 130, 106, f) != c.add(107) { return ForgeCompiled::out(x, f); }
w19 = (*f.add(19) as i64);
} }

'b47: {
'b46: {
'b42: {
'b41: {
'l40: loop {
'b43: {
{ let u = ForgeCompiled::target(c.add(107), w19 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w19); if ForgeCompiled::threw(x) { return 0; }
w56 = ((r as u64) as i64);
} else {
*f.add(19) = (w19 as u64); if ForgeCompiled::call(c, 130, 107, f) != c.add(108) { return ForgeCompiled::out(x, f); }
w56 = (*f.add(56) as i64);
} }
if !(w56 != 0) { break 'b41; }
{ let u = ForgeCompiled::target(c.add(109), w19 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(63), w19); if ForgeCompiled::threw(x) { return 0; }
w20 = ((r as u64) as i64);
} else {
*f.add(19) = (w19 as u64); if ForgeCompiled::call(c, 130, 109, f) != c.add(110) { return ForgeCompiled::out(x, f); }
w20 = (*f.add(20) as i64);
} }
if w20 == 0 { *f.add(20) = (w20 as u64); ForgeCompiled::fault(c, 130, 110, f); break 'b42; }
w51 = (*(w20 as *mut u64).add(3) as i64);
ForgeCompiled::tick(x, t);
if w51 < w18 { break 'b43; }
continue 'l40;
}
w18 = w51;
ForgeCompiled::tick(x, t);
continue 'l40;
}
}
w56 = w18;

if ForgeCompiled::step(c, 130, 113, f) != c.add(114) { return ForgeCompiled::out(x, f); }
w57 = (*f.add(57) as i64);
w21 = w56.wrapping_sub(w57);
if w21 < 0i64 { break 'b46; }
break 'b47;
}
'b45: {
'b44: {
w52 = (*f.add(4) as i64);

if ForgeCompiled::step(c, 130, 117, f) != c.add(118) { break 'b44; }
break 'b45;
}
w53 = (*f.add(4) as i64);

}
ForgeCompiled::fault(c, 130, 122, f);
return ForgeCompiled::out(x, f);
}
w21 = 0i64;

}
'b49: {
'b48: {
if !(w46 >= 0i64) { break 'b48; }
if !(5i64 < w21) { break 'b48; }
w22 = 5i64;
break 'b49;
}
w22 = w21;

}
return w22;
}

unsafe fn f73(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d73(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d73(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 3, 0, f); return ForgeCompiled::out(x, f); }
w6 = (*(w5 as *mut u64).add(1) as i64);
w7 = ((w6 != 0i64) as i64);
return w7;
}

unsafe fn f74(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d74(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d74(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 15) { return 0; }
*f.add(5) = a5 as u64;
*f.add(8) = 0;
*f.add(11) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
'b1: {
w11 = w5; *f.add(11) = w11 as u64;

if ForgeCompiled::step(c, 8, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w12 = (*f.add(12) as i64);

if ForgeCompiled::step(c, 8, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w8 = (*f.add(8) as i64);
w13 = ((w12 == 0) as i64);
w7 = (w13 as u8 as i64);
if w13 != 0 { break 'b1; }
{ let u = ForgeCompiled::target(c.add(6), w8 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(15), w8); if ForgeCompiled::threw(x) { return 0; }
w7 = (((r as u64) as i64) as u8 as i64);
} else {
*f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 8, 6, f) != c.add(7) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);
} }

}
return w7;
}

unsafe fn f75(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d75(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d75(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
'b1: {
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 10, 0, f); return ForgeCompiled::out(x, f); }
w7 = (*(w5 as *mut u64).add(1) as i64);
if !(w7 == 2i64) { break 'b1; }
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(9) = (1i64 as u64); ForgeCompiled::fault(c, 10, 2, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(5) = (1i64 as u8 as i64) as u64;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 10, 3, f); return ForgeCompiled::out(x, f); }
w8 = (*(w5 as *mut u64).add(3) as i64);
ForgeCompiled::frame(x, t, f); *f.add(8) = (w8 as u64); ForgeCompiled::fault(c, 10, 4, f);
return ForgeCompiled::out(x, f);
}
'b3: {
'b2: {
if !(w7 == 1i64) { break 'b2; }
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 10, 6, f); return ForgeCompiled::out(x, f); }
w6 = (*(w5 as *mut u64).add(2) as i64);
break 'b3;
}
w6 = 0i64;

}
return w6;
}

unsafe fn f76(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d76(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d76(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 14) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 0, f); return ForgeCompiled::out(x, f); }
w7 = (*(w5 as *mut u64).add(1) as i64);
if !(w7 == 2i64) { break 'b1; }
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(11) = (1i64 as u64); ForgeCompiled::fault(c, 12, 2, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(5) = (1i64 as u8 as i64) as u64;
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 3, f); return ForgeCompiled::out(x, f); }
w8 = (*(w5 as *mut u64).add(3) as i64);
*f.add(8) = (w8 as u64); ForgeCompiled::fault(c, 12, 4, f);
return ForgeCompiled::out(x, f);
}
'b3: {
'b2: {
if !(w7 == 1i64) { break 'b2; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 6, f); return ForgeCompiled::out(x, f); }
w6 = (*(w5 as *mut u64).add(2) as i64);
break 'b3;
}
w9 = 0i64;
*f.add(9) = (w9 as u64); 
if ForgeCompiled::step(c, 12, 9, f) != c.add(10) { return ForgeCompiled::out(x, f); }
w6 = (*f.add(6) as i64);

}
*f.add(6) = (w6 as u64); 
if ForgeCompiled::step(c, 12, 10, f) != c.add(11) { return ForgeCompiled::out(x, f); }
w10 = (*f.add(10) as i64);
return w10;
}

unsafe fn f77(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d77(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d77(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
{ let u = ForgeCompiled::callee(c.add(0)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d75 as *const () { let r = d75(x, u, f, w5); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, w5); if ForgeCompiled::threw(x) { return 0; } r };
w6 = ((r as u64) as i64);
} else {
ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 2, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w6 = (*f.add(6) as i64);
} }
return w6;
}

unsafe fn f78(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d78(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d78(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 14) { return 0; }
*f.add(5) = a5 as u64;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 0, f); return ForgeCompiled::out(x, f); }
w7 = (*(w5 as *mut u64).add(1) as i64);
if !(w7 == 2i64) { break 'b1; }
if w5 == 0 { *f.add(5) = (w5 as u64); *f.add(11) = (1i64 as u64); ForgeCompiled::fault(c, 12, 2, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(5) = (1i64 as u8 as i64) as u64;
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 3, f); return ForgeCompiled::out(x, f); }
w8 = (*(w5 as *mut u64).add(3) as i64);
*f.add(8) = (w8 as u64); ForgeCompiled::fault(c, 12, 4, f);
return ForgeCompiled::out(x, f);
}
'b3: {
'b2: {
if !(w7 == 1i64) { break 'b2; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 12, 6, f); return ForgeCompiled::out(x, f); }
w6 = ((*(w5 as *mut u64).add(2) as i64) as i32 as i64);
break 'b3;
}
w9 = 0i64;
*f.add(9) = (w9 as u64); 
if ForgeCompiled::step(c, 12, 9, f) != c.add(10) { return ForgeCompiled::out(x, f); }
w6 = (*f.add(6) as i64);

}
*f.add(6) = (w6 as u64); 
if ForgeCompiled::step(c, 12, 10, f) != c.add(11) { return ForgeCompiled::out(x, f); }
w10 = (*f.add(10) as i64);
return w10;
}

unsafe fn f79(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d79(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d79(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 13) { return 0; }
*f.add(5) = a5 as u64;
*f.add(7) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
'b1: {
w9 = w5; *f.add(9) = w9 as u64;

if ForgeCompiled::step(c, 7, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w11 = (*f.add(11) as i64);

if ForgeCompiled::step(c, 7, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);
if !(w11 != 0) { break 'b1; }
{ let u = ForgeCompiled::target(c.add(4), w7 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(13), w7); if ForgeCompiled::threw(x) { return 0; }
w10 = ((r as u64) as i64);
} else {
*f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 7, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
w10 = (*f.add(10) as i64);
} }
return w10;
}
return w5;
}

unsafe fn f80(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d80(x, *f.add(3) as *mut ForgeCallee, f));
}
unsafe fn d80(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = 0;
let mut w6: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
'b1: {
w9 = (*((*c.add(0)).table as *mut u64) as i64);
if w9 == 0 { ForgeCompiled::frame(x, t, f); *f.add(9) = (w9 as u64); ForgeCompiled::fault(c, 15, 1, f); return ForgeCompiled::out(x, f); }
w12 = (*(w9 as *mut u64).add(3) as i64);
w13 = ((w12 > 0i64) as i64);
w6 = (w13 as u8 as i64);
if w13 != 0 { break 'b1; }
w10 = (*((*c.add(5)).table as *mut u64) as i64);
if w10 == 0 { ForgeCompiled::frame(x, t, f); *f.add(10) = (w10 as u64); ForgeCompiled::fault(c, 15, 6, f); return ForgeCompiled::out(x, f); }
w12 = (*(w10 as *mut u64).add(2) as i64);
w6 = ((w12 > 0i64) as i64);

}
'b2: {
w12 = w6;
w5 = (w12 as u8 as i64);
if w12 != 0 { break 'b2; }
w11 = (*((*c.add(11)).table as *mut u64) as i64);
if w11 == 0 { ForgeCompiled::frame(x, t, f); *f.add(11) = (w11 as u64); ForgeCompiled::fault(c, 15, 12, f); return ForgeCompiled::out(x, f); }
w12 = (*(w11 as *mut u64).add(2) as i64);
w5 = ((w12 > 0i64) as i64);

}
return w5;
}

unsafe fn f81(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d81(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64, *f.add(7) as i64));
}
unsafe fn d81(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64, a7: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 26) { return 0; }
*f.add(5) = a5 as u64;
*f.add(9) = 0;
*f.add(14) = 0;
*f.add(15) = 0;
*f.add(17) = 0;
*f.add(20) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = a7;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w14: i64 = 0;
let mut w15: i64 = 0;
let mut w17: i64 = 0;
let mut w18: i64 = 0;
let mut w20: i64 = 0;
let mut w21: i64 = 0;
let mut w22: i64 = 0;
'b2: {
'b1: {
w9 = ForgeCompiled::allocate(f, 6, (*c.add(0)).d); *f.add(9) = w9 as u64;
w14 = w9;
w21 = (*((*c.add(2)).table as *mut u64) as i64);
w22 = (w21.wrapping_add(1i64) as i32 as i64);
*((*c.add(4)).table as *mut u64) = (w22 as i32 as i64) as u64;
if w14 == 0 { *f.add(14) = (w14 as u64); *f.add(21) = (w21 as u64); ForgeCompiled::fault(c, 29, 5, f); return ForgeCompiled::out(x, f); }
*(w14 as *mut u64).add(1) = (w21 as i32 as i64) as u64;
if w9 == 0 { *f.add(5) = (w5 as u64); *f.add(9) = (w9 as u64); ForgeCompiled::fault(c, 29, 6, f); return ForgeCompiled::out(x, f); }
*(w9 as *mut u64).add(2) = w5 as u64;
w15 = w9;
if !(w6 < 1i64) { break 'b1; }
if !(w7 != 0) { break 'b1; }
w10 = (1i64 as i32 as i64);
break 'b2;
}
w10 = (w6 as i32 as i64);

}
'b4: {
'b3: {
if w15 == 0 { *f.add(10) = (w10 as u64); *f.add(15) = (w15 as u64); ForgeCompiled::fault(c, 29, 13, f); return ForgeCompiled::out(x, f); }
*(w15 as *mut u64).add(4) = (w10 as i32 as i64) as u64;
w17 = w9; *f.add(17) = w17 as u64;

if ForgeCompiled::step(c, 29, 15, f) != c.add(16) { return ForgeCompiled::out(x, f); }
w18 = (*f.add(18) as i64);
if !(w6 < 0i64) { break 'b3; }
w11 = (0i64 as i32 as i64);
break 'b4;
}
w11 = (w6 as i32 as i64);

}
w21 = w11;
w22 = w18.wrapping_add(w21);
if w17 == 0 { *f.add(17) = (w17 as u64); *f.add(22) = (w22 as u64); ForgeCompiled::fault(c, 29, 22, f); return ForgeCompiled::out(x, f); }
*(w17 as *mut u64).add(3) = w22 as u64;
if w9 == 0 { *f.add(7) = (w7 as u64); *f.add(9) = (w9 as u64); ForgeCompiled::fault(c, 29, 23, f); return ForgeCompiled::out(x, f); }
*(w9 as *mut u64).add(5) = (w7 as u8 as i64) as u64;
w20 = (*((*c.add(24)).table as *mut u64) as i64);
{ let u = ForgeCompiled::callee(c.add(25)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d42 as *const () { let r = d42(x, u, f.add(26), w20, w9); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(26), w20, w9); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(9) = (w9 as u64); *f.add(20) = (w20 as u64); if ForgeCompiled::call(c, 29, 25, f) != c.add(26) { return ForgeCompiled::out(x, f); }
} }

if ForgeCompiled::step(c, 29, 26, f) != c.add(27) { return ForgeCompiled::out(x, f); }
if w9 == 0 { *f.add(9) = (w9 as u64); ForgeCompiled::fault(c, 29, 27, f); return ForgeCompiled::out(x, f); }
w22 = (*(w9 as *mut u64).add(1) as i64);
return w22;
}

unsafe fn f82(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d82(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d82(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
w6 = (0i64 as i32 as i64);

'b3: {
'b2: {
'l1: loop {
w8 = (*((*c.add(1)).table as *mut u64) as i64);
if w8 == 0 { ForgeCompiled::frame(x, t, f); *f.add(8) = (w8 as u64); ForgeCompiled::fault(c, 13, 2, f); return ForgeCompiled::out(x, f); }
w11 = (*(w8 as *mut u64).add(2) as i64);
if !(w6 < w11) { break 'b2; }
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d12 as *const () { let r = d12(x, u, f, w8, w6); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f, w8, w6); if ForgeCompiled::threw(x) { return 0; } r };
w9 = ((r as u64) as i64);
} else {
ForgeCompiled::frame(x, t, f); *f.add(6) = (w6 as u64); *f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 13, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
w9 = (*f.add(9) as i64);
} }
if w9 == 0 { ForgeCompiled::frame(x, t, f); *f.add(9) = (w9 as u64); ForgeCompiled::fault(c, 13, 5, f); return ForgeCompiled::out(x, f); }
w11 = (*(w9 as *mut u64).add(1) as i64);
if w11 == w5 { break 'b3; }

w6 = (w6.wrapping_add(1i64) as i32 as i64);
ForgeCompiled::tick(x, t);
continue 'l1;
}
}
return 0;
}
w10 = (*((*c.add(8)).table as *mut u64) as i64);
{ let u = ForgeCompiled::callee(c.add(9)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d70 as *const () { let r = d70(x, u, f, w10, w6); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f, w10, w6); if ForgeCompiled::threw(x) { return 0; } r };
} else {
ForgeCompiled::frame(x, t, f); *f.add(6) = (w6 as u64); *f.add(10) = (w10 as u64); if ForgeCompiled::call(c, 13, 9, f) != c.add(10) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f83(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d83(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d83(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 25) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(9) = 0;
*f.add(16) = 0;
*f.add(20) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w14: i64 = 0;
let mut w16: i64 = 0;
let mut w20: i64 = 0;
let mut w21: i64 = 0;
w14 = (*((*c.add(0)).table as *mut u64) as i64);
w8 = (0i64 as i32 as i64);

'b7: {
'b2: {
'l1: loop {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 23, 2, f); return ForgeCompiled::out(x, f); }
w21 = (*(w5 as *mut u64).add(2) as i64);
if !(w8 < w21) { break 'b2; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 23, 4, f); return ForgeCompiled::out(x, f); }
w16 = (*(w5 as *mut u64).add(1) as i64);
{ let a = w16 as *mut u64; let at = w8;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(8) = (w8 as u64); *f.add(16) = (w16 as u64); ForgeCompiled::fault(c, 23, 5, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
w9 = (*(a.add(2) as *mut i64).add(at) as i64); *f.add(9) = w9 as u64;
}
if w9 == w6 { break 'b7; }

'b5: {
'b4: {
w12 = (w14 as u8 as i64);
if w14 != 0 { break 'b4; }
break 'b5;
}
w12 = ((w9 != 0i64) as i64);

}
'b6: {
w21 = w12;
w11 = (w21 as u8 as i64);
if !(w21 != 0) { break 'b6; }

if ForgeCompiled::step(c, 23, 15, f) != c.add(16) { return ForgeCompiled::out(x, f); }
w20 = (*f.add(20) as i64);
if ForgeCompiled::overrides(c.add(16), w9) {
*f.add(11) = (w11 as u64); 
{ let n = ForgeCompiled::step(c, 23, 16, f);
if n == c.add(18) {
w11 = (*f.add(11) as i64);
break 'b6; }
if n != c.add(17) { return ForgeCompiled::out(x, f); } }
}
w11 = ForgeCompiled::same_value(w9, w20);

}
'b8: {
w10 = (w11 as u8 as i64);
ForgeCompiled::tick(x, t);
if !(w10 != 0) { break 'b8; }
break 'b7;
}
w8 = (w8.wrapping_add(1i64) as i32 as i64);
ForgeCompiled::tick(x, t);
continue 'l1;
}
}
return (-1i64);
}
return w8;
}

unsafe fn f84(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d84(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d84(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 3, 0, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(1) = w6 as u64;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(9) = ((-1i64) as u64); ForgeCompiled::fault(c, 3, 1, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = ((-1i64) as i32 as i64) as u64;
return 0;
}

unsafe fn f85(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d85(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64, *f.add(7) as i64));
}
unsafe fn d85(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64, a7: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 13) { return 0; }
*f.add(5) = a5 as u64;
*f.add(7) = a7 as u64;
*f.add(10) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = a7;
let mut w8: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
'b2: {
'b1: {
if w6 < 0i64 { break 'b1; }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 8, 1, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut u64).add(2) as i64);
if !(w6 >= w11) { break 'b2; }

}
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 8, 3, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut u64).add(2) as i64);
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d11 as *const () { let r = d11(x, u, f.add(13), w6, w11); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(13), w6, w11); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(6) = (w6 as u64); *f.add(11) = (w11 as u64); if ForgeCompiled::call(c, 8, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
} }

}
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 8, 5, f); return ForgeCompiled::out(x, f); }
w10 = (*(w5 as *mut u64).add(1) as i64);
{ let a = w10 as *mut u64; let at = w6;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(6) = (w6 as u64); *f.add(7) = (w7 as u64); *f.add(10) = (w10 as u64); ForgeCompiled::fault(c, 8, 6, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
*(a.add(2) as *mut i64).add(at) = w7 as i64;
}
return 0;
}

unsafe fn f86(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d86(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64, *f.add(7) as i64));
}
unsafe fn d86(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64, a7: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = a7;
let mut w8: i64 = 0;
{ let u = ForgeCompiled::callee(c.add(0)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d85 as *const () { let r = d85(x, u, f, w5, w6, w7); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64, i64) -> i64>(p)(x, u, f, w5, w6, w7); if ForgeCompiled::threw(x) { return 0; } r };
} else {
ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); *f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 2, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
} }
return 0;
}

unsafe fn f87(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d87(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d87(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 2, 0, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = (w6 as i32 as i64) as u64;
return 0;
}

unsafe fn f88(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d88(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d88(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 11) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
*f.add(7) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
w6 = (*ForgeCompiled::constants(t).add(0) as i64);
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 4, 1, f); return ForgeCompiled::out(x, f); }
w8 = (*(w5 as *mut u64).add(2) as i64);
*f.add(6) = (w6 as u64); *f.add(8) = (w8 as u64); 
if ForgeCompiled::step(c, 4, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);
return w7;
}

unsafe fn f89(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d89(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d89(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 14) { return 0; }
*f.add(5) = a5 as u64;
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 9, 0, f); return ForgeCompiled::out(x, f); }
w11 = (*(w5 as *mut i64).add(1));
if !(w11 == 1i64) { break 'b1; }
w8 = ForgeCompiled::allocate(f, 3, (*c.add(2)).d); *f.add(8) = w8 as u64;
{ let a = w5 as *mut u64; let at = 0i64;
if a.is_null() || (at as u64) >= *a.add(1) { *f.add(5) = (w5 as u64); *f.add(12) = (0i64 as u64); ForgeCompiled::fault(c, 9, 3, f); return ForgeCompiled::out(x, f); }
let at = at as usize;
w9 = (*(a.add(2) as *mut i64).add(at) as i64);
}
*f.add(9) = (w9 as u64); 
if ForgeCompiled::step(c, 9, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
w11 = (*f.add(11) as i64);
if w8 == 0 { *f.add(8) = (w8 as u64); *f.add(11) = (w11 as u64); ForgeCompiled::fault(c, 9, 5, f); return ForgeCompiled::out(x, f); }
*(w8 as *mut u64).add(2) = (w11 as i32 as i64) as u64;
return w8;
}
w10 = 0i64;
return w10;
}

unsafe fn f90(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d90(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d90(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 3, 0, f); return ForgeCompiled::out(x, f); }
w6 = (*(w5 as *mut u64).add(2) as i64);
w7 = (w6.wrapping_mul(2i64) as i32 as i64);
return w7;
}

unsafe fn f91(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d91(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d91(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
if w5 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (1i64 as u64); ForgeCompiled::fault(c, 2, 0, f); return ForgeCompiled::out(x, f); }
*(w5 as *mut u64).add(2) = (1i64 as i32 as i64) as u64;
return 0;
}

unsafe fn f92(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d92(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d92(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 10) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
*f.add(7) = 0;
let c = ForgeCompiled::code(t);
let mut w6: i64 = 0;
let mut w7: i64 = 0;
w6 = ForgeCompiled::allocate(f, 3, (*c.add(0)).d); *f.add(6) = w6 as u64;
w7 = (*ForgeCompiled::constants(t).add(0) as i64);
{ let u = ForgeCompiled::callee(c.add(2)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d9 as *const () { let r = d9(x, u, f.add(10), w6, w7); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(10), w6, w7); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(6) = (w6 as u64); *f.add(7) = (w7 as u64); if ForgeCompiled::call(c, 4, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
} }
*f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 4, 3, f);
return ForgeCompiled::out(x, f);
}

unsafe fn f93(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d93(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d93(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 14) { return 0; }
*f.add(5) = a5 as u64;
*f.add(8) = 0;
*f.add(9) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
'b1: {
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 7, 0, f); return ForgeCompiled::out(x, f); }
w10 = (*(w5 as *mut i64).add(1));
if !(w10 == 0i64) { break 'b1; }
w8 = ForgeCompiled::allocate(f, 3, (*c.add(2)).d);
if w8 == 0 { *f.add(8) = (w8 as u64); *f.add(11) = (1i64 as u64); ForgeCompiled::fault(c, 7, 3, f); return ForgeCompiled::out(x, f); }
*(w8 as *mut u64).add(2) = (1i64 as i32 as i64) as u64;
return w8;
}
w9 = 0i64;
return w9;
}

unsafe fn f94(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d94(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64, *f.add(7) as i64, *f.add(8) as i64, *f.add(9) as i64, *f.add(10) as i64, *f.add(11) as i64, *f.add(12) as i64, *f.add(13) as i64, *f.add(14) as i64, *f.add(15) as i64));
}
unsafe fn d94(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64, a7: i64, a8: i64, a9: i64, a10: i64, a11: i64, a12: i64, a13: i64, a14: i64, a15: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 43) { return 0; }
*f.add(11) = a11 as u64;
*f.add(18) = 0;
*f.add(19) = 0;
*f.add(20) = 0;
*f.add(21) = 0;
*f.add(22) = 0;
*f.add(23) = 0;
*f.add(24) = 0;
*f.add(25) = 0;
*f.add(26) = 0;
*f.add(27) = 0;
*f.add(28) = 0;
*f.add(29) = 0;
*f.add(30) = 0;
*f.add(31) = 0;
*f.add(32) = 0;
*f.add(33) = 0;
*f.add(34) = 0;
*f.add(35) = 0;
*f.add(36) = 0;
*f.add(37) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = a7;
let mut w8: i64 = a8;
let mut w9: i64 = a9;
let mut w10: i64 = a10;
let mut w11: i64 = a11;
let mut w12: i64 = a12;
let mut w13: i64 = a13;
let mut w14: i64 = a14;
let mut w15: i64 = a15;
let mut w16: i64 = 0;
let mut w18: i64 = 0;
let mut w19: i64 = 0;
let mut w20: i64 = 0;
let mut w21: i64 = 0;
let mut w22: i64 = 0;
let mut w23: i64 = 0;
let mut w24: i64 = 0;
let mut w25: i64 = 0;
let mut w26: i64 = 0;
let mut w27: i64 = 0;
let mut w28: i64 = 0;
let mut w29: i64 = 0;
let mut w30: i64 = 0;
let mut w31: i64 = 0;
let mut w32: i64 = 0;
let mut w33: i64 = 0;
let mut w34: i64 = 0;
let mut w35: i64 = 0;
let mut w36: i64 = 0;
let mut w37: i64 = 0;
w18 = (*ForgeCompiled::constants(t).add(0) as i64);
w19 = (*ForgeCompiled::constants(t).add(1) as i64);
*f.add(5) = (w5 as u64); *f.add(18) = (w18 as u64); *f.add(19) = (w19 as u64); 
if ForgeCompiled::step(c, 21, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w20 = (*f.add(20) as i64);
*f.add(6) = (w6 as u64); 
if ForgeCompiled::step(c, 21, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
w21 = (*f.add(21) as i64);
w22 = (*ForgeCompiled::constants(t).add(1) as i64);
w23 = (*ForgeCompiled::constants(t).add(1) as i64);
*f.add(7) = (w7 as u64); *f.add(22) = (w22 as u64); *f.add(23) = (w23 as u64); 
if ForgeCompiled::step(c, 21, 6, f) != c.add(7) { return ForgeCompiled::out(x, f); }
w24 = (*f.add(24) as i64);
*f.add(8) = (w8 as u64); *f.add(40) = ((*ForgeCompiled::constants(t).add(2) as i64) as u64); *f.add(41) = ((*ForgeCompiled::constants(t).add(3) as i64) as u64); 
if ForgeCompiled::step(c, 21, 7, f) != c.add(8) { return ForgeCompiled::out(x, f); }
w25 = (*f.add(25) as i64);
w26 = (*ForgeCompiled::constants(t).add(1) as i64);
*f.add(26) = (w26 as u64); 
if ForgeCompiled::step(c, 21, 9, f) != c.add(10) { return ForgeCompiled::out(x, f); }
w27 = (*f.add(27) as i64);
*f.add(9) = (w9 as u64); 
if ForgeCompiled::step(c, 21, 10, f) != c.add(11) { return ForgeCompiled::out(x, f); }
w28 = (*f.add(28) as i64);
w29 = (*ForgeCompiled::constants(t).add(1) as i64);
w30 = (*ForgeCompiled::constants(t).add(1) as i64);
w31 = (*ForgeCompiled::constants(t).add(1) as i64);
w32 = (*ForgeCompiled::constants(t).add(1) as i64);
*f.add(10) = (w10 as u64); *f.add(12) = (w12 as u64); *f.add(29) = (w29 as u64); *f.add(30) = (w30 as u64); *f.add(31) = (w31 as u64); *f.add(32) = (w32 as u64); 
if ForgeCompiled::step(c, 21, 15, f) != c.add(16) { return ForgeCompiled::out(x, f); }
w33 = (*f.add(33) as i64);
*f.add(13) = (w13 as u64); 
if ForgeCompiled::step(c, 21, 16, f) != c.add(17) { return ForgeCompiled::out(x, f); }
w34 = (*f.add(34) as i64);
w35 = (*ForgeCompiled::constants(t).add(1) as i64);
w36 = (*ForgeCompiled::constants(t).add(1) as i64);
*f.add(14) = (w14 as u64); *f.add(15) = (w15 as u64); *f.add(35) = (w35 as u64); *f.add(36) = (w36 as u64); 
if ForgeCompiled::step(c, 21, 19, f) != c.add(20) { return ForgeCompiled::out(x, f); }
w37 = (*f.add(37) as i64);
return w37;
}

unsafe fn f95(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d95(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d95(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: f64 = f64::from_bits(a5 as u64);
let mut w6: f64 = 0.0;
w6 = (w5 / 2.0f64);
return (w6.to_bits() as i64);
}

unsafe fn f96(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d96(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d96(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: f64 = f64::from_bits(a5 as u64);
let mut w7: f64 = 0.0;
w7 = ((w5 / 2.0f64) / 2.0f64);
return (w7.to_bits() as i64);
}

unsafe fn f97(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d97(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d97(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
if w6 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 2, 0, f); return ForgeCompiled::out(x, f); }
w7 = (w5.wrapping_div(w6) as i32 as i64);
return w7;
}

unsafe fn f98(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d98(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d98(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
if w6 == 0 { ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); *f.add(6) = (w6 as u64); ForgeCompiled::fault(c, 3, 0, f); return ForgeCompiled::out(x, f); }
w7 = (w5.wrapping_div(w6) as i32 as i64);
w8 = (w7.wrapping_add(1i64) as i32 as i64);
return w8;
}

unsafe fn f99(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d99(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d99(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
{ let u = ForgeCompiled::target(c.add(0), w5 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, w5); if ForgeCompiled::threw(x) { return 0; }
w8 = ((r as u64) as i64);
} else {
ForgeCompiled::frame(x, t, f); *f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 2, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w8 = (*f.add(8) as i64);
} }
return w8;
}

unsafe fn f100(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d100(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d100(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;
let mut w15: i64 = 0;
'b1: {
if !(w5 == 0i64) { break 'b1; }
w8 = 0i64;
return w8;
}
'b3: {
'b2: {
if !ForgeCompiled::enter(x, t, f, 19) { return 0; }
*f.add(6) = 0;
*f.add(7) = 0;
*f.add(8) = 0;
*f.add(11) = 0;
*f.add(12) = 0;
*f.add(13) = 0;
*f.add(14) = 0;
if 2i64 == 0 { *f.add(5) = (w5 as u64); *f.add(17) = (2i64 as u64); ForgeCompiled::fault(c, 18, 3, f); return ForgeCompiled::out(x, f); }
w15 = (w5.wrapping_rem(2i64) as i32 as i64);
if !(w15 == 0i64) { break 'b2; }
w11 = ForgeCompiled::allocate(f, 3, (*c.add(5)).d);
if w11 == 0 { *f.add(5) = (w5 as u64); *f.add(11) = (w11 as u64); ForgeCompiled::fault(c, 18, 6, f); return ForgeCompiled::out(x, f); }
*(w11 as *mut u64).add(2) = (w5 as i32 as i64) as u64;
w7 = w11;
break 'b3;
}
w12 = ForgeCompiled::allocate(f, 3, (*c.add(9)).d);
if w12 == 0 { *f.add(5) = (w5 as u64); *f.add(12) = (w12 as u64); ForgeCompiled::fault(c, 18, 10, f); return ForgeCompiled::out(x, f); }
*(w12 as *mut u64).add(2) = (w5 as i32 as i64) as u64;
w7 = w12;

}
w6 = w7; *f.add(6) = w6 as u64;
w13 = w6; *f.add(13) = w13 as u64;
w15 = (w5.wrapping_sub(1i64) as i32 as i64);
{ let r = d100(x, t, f.add(19), w15); if ForgeCompiled::threw(x) { return 0; }
w14 = ((r as u64) as i64);
}
if w13 == 0 { *f.add(13) = (w13 as u64); *f.add(14) = (w14 as u64); ForgeCompiled::fault(c, 18, 16, f); return ForgeCompiled::out(x, f); }
*(w13 as *mut u64).add(1) = w14 as u64;
return w6;
}

unsafe fn f101(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d101(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d101(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
'b1: {
if !(w5 == 0i64) { break 'b1; }
return 0i64;
}
if !ForgeCompiled::enter(x, t, f, 14) { return 0; }
*f.add(5) = a5 as u64;
*f.add(8) = 0;
{ let u = ForgeCompiled::callee(c.add(2)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d99 as *const () { let r = d99(x, u, f.add(14), w5); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(14), w5); if ForgeCompiled::threw(x) { return 0; } r };
w9 = ((r as u64) as i64);
} else {
*f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 7, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w9 = (*f.add(9) as i64);
} }
if w5 == 0 { *f.add(5) = (w5 as u64); ForgeCompiled::fault(c, 7, 3, f); return ForgeCompiled::out(x, f); }
w8 = (*(w5 as *mut u64).add(1) as i64);
{ let r = d101(x, t, f.add(14), w8); if ForgeCompiled::threw(x) { return 0; }
w10 = ((r as u64) as i64);
}
w11 = (w9.wrapping_add(w10) as i32 as i64);
return w11;
}

unsafe fn f102(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d102(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d102(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
'b2: {
'b1: {
if !(w5 == 0i64) { break 'b1; }
w6 = (0i64 as u8 as i64);
break 'b2;
}
w8 = (w5.wrapping_sub(1i64) as i32 as i64);
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d103 as *const () { let r = d103(x, u, f, w8); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, w8); if ForgeCompiled::threw(x) { return 0; } r };
w6 = (((r as u64) as i64) as u8 as i64);
} else {
ForgeCompiled::frame(x, t, f); *f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 6, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
w6 = (*f.add(6) as i64);
} }

}
return w6;
}

unsafe fn f103(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d103(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d103(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w8: i64 = 0;
'b2: {
'b1: {
if !(w5 == 0i64) { break 'b1; }
w6 = (1i64 as u8 as i64);
break 'b2;
}
w8 = (w5.wrapping_sub(1i64) as i32 as i64);
{ let u = ForgeCompiled::callee(c.add(4)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d102 as *const () { let r = d102(x, u, f, w8); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, w8); if ForgeCompiled::threw(x) { return 0; } r };
w6 = (((r as u64) as i64) as u8 as i64);
} else {
ForgeCompiled::frame(x, t, f); *f.add(8) = (w8 as u64); if ForgeCompiled::call(c, 6, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
w6 = (*f.add(6) as i64);
} }

}
return w6;
}

unsafe fn f104(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d104(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d104(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = a6;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
w7 = ForgeCompiled::int_at(w5);
w8 = ForgeCompiled::int_at(w6);
ForgeCompiled::put_int_at(w5, w8);
ForgeCompiled::put_int_at(w6, w7);
return 0;
}

unsafe fn f105(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d105(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d105(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 18) { return 0; }
*f.add(5) = a5 as u64;
*f.add(7) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
*f.add(11) = 0;
*f.add(12) = 0;
*f.add(14) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w14: i64 = 0;
let mut w15: i64 = 0;
'b1: {
w9 = (*ForgeCompiled::constants(t).add(0) as i64); *f.add(9) = w9 as u64;
{ let u = ForgeCompiled::delegated(w5 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if *(w5 as *mut i64).add(1) != 0 { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(18), *(w5 as *mut i64).add(1)) } else { std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64>(p)(x, u, f.add(18)) }; if ForgeCompiled::threw(x) { ForgeCompiled::caught(x, f); break 'b1; }
w15 = ((r as u64) as i64);
} else {
*f.add(5) = (w5 as u64); if ForgeCompiled::call(c, 12, 1, f) != c.add(2) { break 'b1; }
w15 = (*f.add(15) as i64);
} }
*f.add(15) = (w15 as u64); 
if ForgeCompiled::step(c, 12, 2, f) != c.add(3) { break 'b1; }
w10 = (*f.add(10) as i64);

if ForgeCompiled::step(c, 12, 3, f) != c.add(4) { break 'b1; }
w11 = (*f.add(11) as i64);
return w11;
}
'b2: {
w12 = (*f.add(4) as i64); *f.add(12) = w12 as u64;

if ForgeCompiled::step(c, 12, 6, f) != c.add(7) { return ForgeCompiled::out(x, f); }
w15 = (*f.add(15) as i64);
if !(w15 != 0) { break 'b2; }
w7 = w12;
if w7 == 0 { *f.add(7) = (w7 as u64); ForgeCompiled::fault(c, 12, 9, f); return ForgeCompiled::out(x, f); }
w14 = (*(w7 as *mut u64).add(1) as i64);
return w14;
}
ForgeCompiled::fault(c, 12, 11, f);
return ForgeCompiled::out(x, f);
}

unsafe fn f106(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d106(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d106(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
w6 = (w5.wrapping_add(1i64) as i32 as i64);
{ let r = d106(x, t, f, w6); if ForgeCompiled::threw(x) { return 0; }
w7 = ((r as u64) as i64);
}
w6 = (w7.wrapping_add(1i64) as i32 as i64);
return w6;
}

unsafe fn f107(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d107(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d107(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
let mut w6: i64 = 0;
let mut w7: i64 = 0;
if 0i64 == 0 { ForgeCompiled::frame(x, t, f); *f.add(8) = (1i64 as u64); *f.add(9) = (0i64 as u64); ForgeCompiled::fault(c, 3, 0, f); return ForgeCompiled::out(x, f); }
w6 = (1i64.wrapping_div(0i64) as i32 as i64);
w7 = (w6.wrapping_add(1i64) as i32 as i64);
return w7;
}

unsafe fn f108(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d108(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d108(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w6: i64 = 0;
let mut w7: i64 = 0;
w6 = 0i64;
{ let u = ForgeCompiled::target(c.add(1), w6 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, w6); if ForgeCompiled::threw(x) { return 0; }
w7 = ((r as u64) as i64);
} else {
ForgeCompiled::frame(x, t, f); *f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 3, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);
} }
return w7;
}

unsafe fn f109(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d109(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d109(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 10) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
let c = ForgeCompiled::code(t);
let mut w6: i64 = 0;
let mut w7: i64 = 0;
w6 = ForgeCompiled::allocate(f, 3, (*c.add(0)).d);
if w6 == 0 { *f.add(6) = (w6 as u64); *f.add(8) = (1i64 as u64); ForgeCompiled::fault(c, 4, 1, f); return ForgeCompiled::out(x, f); }
*(w6 as *mut u64).add(2) = (1i64 as i32 as i64) as u64;
{ let u = ForgeCompiled::target(c.add(2), w6 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(10), w6); if ForgeCompiled::threw(x) { return 0; }
w7 = ((r as u64) as i64);
} else {
*f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 4, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);
} }
return w7;
}

unsafe fn f110(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d110(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d110(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 10) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = 0;
let c = ForgeCompiled::code(t);
let mut w6: i64 = 0;
let mut w7: i64 = 0;
w6 = ForgeCompiled::allocate(f, 3, (*c.add(0)).d);
if w6 == 0 { *f.add(6) = (w6 as u64); *f.add(8) = (4i64 as u64); ForgeCompiled::fault(c, 4, 1, f); return ForgeCompiled::out(x, f); }
*(w6 as *mut u64).add(2) = (4i64 as i32 as i64) as u64;
{ let u = ForgeCompiled::target(c.add(2), w6 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(10), w6); if ForgeCompiled::threw(x) { return 0; }
w7 = ((r as u64) as i64);
} else {
*f.add(6) = (w6 as u64); if ForgeCompiled::call(c, 4, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w7 = (*f.add(7) as i64);
} }
return w7;
}

unsafe fn f111(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d111(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d111(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
if !ForgeCompiled::begin(x, t, f) { return 0; }
let c = ForgeCompiled::code(t);
let mut w6: i64 = 0;
let mut w7: i64 = 0;
{ let u = ForgeCompiled::callee(c.add(0)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d106 as *const () { let r = d106(x, u, f, 1i64); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f, 1i64); if ForgeCompiled::threw(x) { return 0; } r };
w6 = ((r as u64) as i64);
} else {
ForgeCompiled::frame(x, t, f); *f.add(8) = (1i64 as u64); if ForgeCompiled::call(c, 3, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w6 = (*f.add(6) as i64);
} }
w7 = (w6.wrapping_add(1i64) as i32 as i64);
return w7;
}

unsafe fn f112(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d112(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64));
}
unsafe fn d112(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64) -> i64 {
let c = ForgeCompiled::code(t);
return 4i64;
}

unsafe fn f113(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d113(x, *f.add(3) as *mut ForgeCallee, f));
}
unsafe fn d113(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 103) { return 0; }
*f.add(8) = 0;
*f.add(9) = 0;
*f.add(10) = 0;
*f.add(11) = 0;
*f.add(12) = 0;
*f.add(13) = 0;
*f.add(14) = 0;
*f.add(15) = 0;
*f.add(16) = 0;
*f.add(17) = 0;
*f.add(18) = 0;
*f.add(19) = 0;
*f.add(20) = 0;
*f.add(21) = 0;
*f.add(22) = 0;
*f.add(23) = 0;
*f.add(24) = 0;
*f.add(25) = 0;
*f.add(26) = 0;
*f.add(27) = 0;
*f.add(28) = 0;
*f.add(29) = 0;
*f.add(30) = 0;
*f.add(31) = 0;
*f.add(32) = 0;
*f.add(33) = 0;
*f.add(34) = 0;
*f.add(35) = 0;
*f.add(37) = 0;
*f.add(38) = 0;
*f.add(39) = 0;
*f.add(40) = 0;
*f.add(41) = 0;
*f.add(42) = 0;
*f.add(43) = 0;
*f.add(44) = 0;
*f.add(45) = 0;
*f.add(46) = 0;
*f.add(47) = 0;
*f.add(48) = 0;
*f.add(49) = 0;
*f.add(50) = 0;
*f.add(51) = 0;
*f.add(52) = 0;
*f.add(53) = 0;
*f.add(54) = 0;
*f.add(55) = 0;
*f.add(56) = 0;
*f.add(57) = 0;
*f.add(58) = 0;
*f.add(59) = 0;
*f.add(60) = 0;
*f.add(61) = 0;
*f.add(62) = 0;
*f.add(63) = 0;
*f.add(64) = 0;
*f.add(65) = 0;
*f.add(67) = 0;
*f.add(68) = 0;
*f.add(69) = 0;
*f.add(70) = 0;
*f.add(71) = 0;
*f.add(72) = 0;
*f.add(73) = 0;
*f.add(74) = 0;
*f.add(75) = 0;
*f.add(76) = 0;
*f.add(77) = 0;
*f.add(78) = 0;
*f.add(79) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = 0;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w9: i64 = 0;
let mut w10: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;
let mut w15: i64 = 0;
let mut w16: i64 = 0;
let mut w17: i64 = 0;
let mut w18: i64 = 0;
let mut w19: i64 = 0;
let mut w20: i64 = 0;
let mut w21: i64 = 0;
let mut w22: i64 = 0;
let mut w23: i64 = 0;
let mut w24: i64 = 0;
let mut w25: i64 = 0;
let mut w26: i64 = 0;
let mut w27: i64 = 0;
let mut w28: i64 = 0;
let mut w29: i64 = 0;
let mut w30: i64 = 0;
let mut w31: i64 = 0;
let mut w32: i64 = 0;
let mut w33: i64 = 0;
let mut w34: i64 = 0;
let mut w35: i64 = 0;
let mut w37: i64 = 0;
let mut w38: i64 = 0;
let mut w39: i64 = 0;
let mut w40: i64 = 0;
let mut w41: i64 = 0;
let mut w42: i64 = 0;
let mut w43: i64 = 0;
let mut w44: i64 = 0;
let mut w45: i64 = 0;
let mut w46: i64 = 0;
let mut w47: i64 = 0;
let mut w48: i64 = 0;
let mut w49: i64 = 0;
let mut w50: i64 = 0;
let mut w51: i64 = 0;
let mut w52: i64 = 0;
let mut w53: i64 = 0;
let mut w54: i64 = 0;
let mut w55: i64 = 0;
let mut w56: i64 = 0;
let mut w57: i64 = 0;
let mut w58: i64 = 0;
let mut w59: i64 = 0;
let mut w60: i64 = 0;
let mut w61: i64 = 0;
let mut w62: i64 = 0;
let mut w63: i64 = 0;
let mut w64: i64 = 0;
let mut w65: i64 = 0;
let mut w67: i64 = 0;
let mut w68: i64 = 0;
let mut w69: i64 = 0;
let mut w70: i64 = 0;
let mut w71: i64 = 0;
let mut w72: i64 = 0;
let mut w73: i64 = 0;
let mut w74: i64 = 0;
let mut w75: i64 = 0;
let mut w76: i64 = 0;
let mut w77: i64 = 0;
let mut w78: i64 = 0;
let mut w79: i64 = 0;
let mut w81: i64 = 0;
let mut w82: i64 = 0;
'b2: {
w8 = (*ForgeCompiled::constants(t).add(0) as i64);
{ let u = ForgeCompiled::callee(c.add(1)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d94 as *const () { let r = d94(x, u, f.add(103), 1i64, 4612811918334230528i64, 3i64, 1i64, (-4620693217682128896i64), 6i64, w8, 8i64, 4621396905123905536i64, 10i64, 11i64); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) -> i64>(p)(x, u, f.add(103), 1i64, 4612811918334230528i64, 3i64, 1i64, (-4620693217682128896i64), 6i64, w8, 8i64, 4621396905123905536i64, 10i64, 11i64); if ForgeCompiled::threw(x) { return 0; } r };
w9 = ((r as u64) as i64);
} else {
*f.add(8) = (w8 as u64); *f.add(84) = (1i64 as u64); *f.add(85) = (4612811918334230528i64 as u64); *f.add(86) = (3i64 as u64); *f.add(87) = ((-4620693217682128896i64) as u64); *f.add(88) = (6i64 as u64); *f.add(89) = (8i64 as u64); *f.add(90) = (4621396905123905536i64 as u64); *f.add(91) = (10i64 as u64); *f.add(92) = (11i64 as u64); if ForgeCompiled::call(c, 100, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w9 = (*f.add(9) as i64);
} }
w10 = (*ForgeCompiled::constants(t).add(10) as i64);
*f.add(9) = (w9 as u64); *f.add(10) = (w10 as u64); 
if ForgeCompiled::step(c, 100, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
w11 = (*f.add(11) as i64);
*f.add(85) = (4612811918334230528i64 as u64); 
if ForgeCompiled::step(c, 100, 4, f) != c.add(5) { return ForgeCompiled::out(x, f); }
w12 = (*f.add(12) as i64);
w13 = (*ForgeCompiled::constants(t).add(10) as i64);
*f.add(13) = (w13 as u64); *f.add(94) = (4i64 as u64); 
if ForgeCompiled::step(c, 100, 6, f) != c.add(7) { return ForgeCompiled::out(x, f); }
w14 = (*f.add(14) as i64);
*((*c.add(7)).table as *mut u64) = w14 as u64;
w15 = (*((*c.add(8)).table as *mut u64) as i64); *f.add(15) = w15 as u64;
w16 = (*ForgeCompiled::constants(t).add(12) as i64); *f.add(16) = w16 as u64;
w17 = ForgeCompiled::allocate(f, 1, (*c.add(10)).d);
*f.add(17) = (w17 as u64); 
if ForgeCompiled::step(c, 100, 11, f) != c.add(12) { return ForgeCompiled::out(x, f); }
w18 = (*f.add(18) as i64);
{ let u = ForgeCompiled::callee(c.add(12)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d105 as *const () { let r = d105(x, u, f.add(103), w18); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(103), w18); if ForgeCompiled::threw(x) { return 0; } r };
w19 = ((r as u64) as i64);
} else {
*f.add(18) = (w18 as u64); if ForgeCompiled::call(c, 100, 12, f) != c.add(13) { return ForgeCompiled::out(x, f); }
w19 = (*f.add(19) as i64);
} }
w20 = (*ForgeCompiled::constants(t).add(12) as i64);
*f.add(19) = (w19 as u64); *f.add(20) = (w20 as u64); 
if ForgeCompiled::step(c, 100, 14, f) != c.add(15) { return ForgeCompiled::out(x, f); }
w21 = (*f.add(21) as i64);
w22 = ForgeCompiled::allocate(f, 1, (*c.add(15)).d);
*f.add(22) = (w22 as u64); 
if ForgeCompiled::step(c, 100, 16, f) != c.add(17) { return ForgeCompiled::out(x, f); }
w23 = (*f.add(23) as i64);
{ let u = ForgeCompiled::callee(c.add(17)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d105 as *const () { let r = d105(x, u, f.add(103), w23); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(103), w23); if ForgeCompiled::threw(x) { return 0; } r };
w24 = ((r as u64) as i64);
} else {
*f.add(23) = (w23 as u64); if ForgeCompiled::call(c, 100, 17, f) != c.add(18) { return ForgeCompiled::out(x, f); }
w24 = (*f.add(24) as i64);
} }
w25 = (*ForgeCompiled::constants(t).add(12) as i64);
*f.add(24) = (w24 as u64); *f.add(25) = (w25 as u64); 
if ForgeCompiled::step(c, 100, 19, f) != c.add(20) { return ForgeCompiled::out(x, f); }
w26 = (*f.add(26) as i64);
w27 = ForgeCompiled::allocate(f, 1, (*c.add(20)).d);
*f.add(27) = (w27 as u64); 
if ForgeCompiled::step(c, 100, 21, f) != c.add(22) { return ForgeCompiled::out(x, f); }
w28 = (*f.add(28) as i64);
{ let u = ForgeCompiled::callee(c.add(22)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d105 as *const () { let r = d105(x, u, f.add(103), w28); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(103), w28); if ForgeCompiled::threw(x) { return 0; } r };
w29 = ((r as u64) as i64);
} else {
*f.add(28) = (w28 as u64); if ForgeCompiled::call(c, 100, 22, f) != c.add(23) { return ForgeCompiled::out(x, f); }
w29 = (*f.add(29) as i64);
} }
w30 = (*ForgeCompiled::constants(t).add(12) as i64);
*f.add(29) = (w29 as u64); *f.add(30) = (w30 as u64); 
if ForgeCompiled::step(c, 100, 24, f) != c.add(25) { return ForgeCompiled::out(x, f); }
w31 = (*f.add(31) as i64);
w32 = ForgeCompiled::allocate(f, 1, (*c.add(25)).d);
*f.add(32) = (w32 as u64); 
if ForgeCompiled::step(c, 100, 26, f) != c.add(27) { return ForgeCompiled::out(x, f); }
w33 = (*f.add(33) as i64);
{ let u = ForgeCompiled::callee(c.add(27)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d105 as *const () { let r = d105(x, u, f.add(103), w33); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(103), w33); if ForgeCompiled::threw(x) { return 0; } r };
w34 = ((r as u64) as i64);
} else {
*f.add(33) = (w33 as u64); if ForgeCompiled::call(c, 100, 27, f) != c.add(28) { return ForgeCompiled::out(x, f); }
w34 = (*f.add(34) as i64);
} }
*f.add(34) = (w34 as u64); 
if ForgeCompiled::step(c, 100, 28, f) != c.add(29) { return ForgeCompiled::out(x, f); }
w35 = (*f.add(35) as i64);
*((*c.add(29)).table as *mut u64) = w35 as u64;
w7 = (0i64 as i32 as i64);
w5 = (0i64 as i32 as i64);
if !(w5 < 30i64) { break 'b2; }

'l1: loop {
w81 = w7;
{ let u = ForgeCompiled::callee(c.add(34)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d100 as *const () { let r = d100(x, u, f.add(103), 100i64); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(103), 100i64); if ForgeCompiled::threw(x) { return 0; } r };
w37 = ((r as u64) as i64);
} else {
*f.add(97) = (100i64 as u64); if ForgeCompiled::call(c, 100, 34, f) != c.add(35) { return ForgeCompiled::out(x, f); }
w37 = (*f.add(37) as i64);
} }
{ let u = ForgeCompiled::callee(c.add(35)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d101 as *const () { let r = d101(x, u, f.add(103), w37); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(103), w37); if ForgeCompiled::threw(x) { return 0; } r };
w82 = ((r as u64) as i64);
} else {
*f.add(37) = (w37 as u64); if ForgeCompiled::call(c, 100, 35, f) != c.add(36) { return ForgeCompiled::out(x, f); }
w82 = (*f.add(82) as i64);
} }
w7 = (w81.wrapping_add(w82) as i32 as i64);
w5 = (w5.wrapping_add(1i64) as i32 as i64);
ForgeCompiled::tick(x, t);
if w5 < 30i64 { continue 'l1; }
break 'b2;
}
}
'b3: {
w38 = (*((*c.add(39)).table as *mut u64) as i64); *f.add(38) = w38 as u64;
w39 = (*ForgeCompiled::constants(t).add(12) as i64);
w40 = (*ForgeCompiled::constants(t).add(10) as i64);
*f.add(7) = (w7 as u64); *f.add(39) = (w39 as u64); *f.add(40) = (w40 as u64); 
if ForgeCompiled::step(c, 100, 42, f) != c.add(43) { return ForgeCompiled::out(x, f); }
w41 = (*f.add(41) as i64);
{ let u = ForgeCompiled::callee(c.add(43)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d103 as *const () { let r = d103(x, u, f.add(103), 1001i64); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(103), 1001i64); if ForgeCompiled::threw(x) { return 0; } r };
w81 = ((r as u64) as i64);
} else {
*f.add(98) = (1001i64 as u64); if ForgeCompiled::call(c, 100, 43, f) != c.add(44) { return ForgeCompiled::out(x, f); }
w81 = (*f.add(81) as i64);
} }
*f.add(81) = (w81 as u64); *f.add(99) = ((*ForgeCompiled::constants(t).add(16) as i64) as u64); *f.add(100) = ((*ForgeCompiled::constants(t).add(17) as i64) as u64); 
if ForgeCompiled::step(c, 100, 44, f) != c.add(45) { return ForgeCompiled::out(x, f); }
w42 = (*f.add(42) as i64);
w43 = (*ForgeCompiled::constants(t).add(10) as i64);
*f.add(43) = (w43 as u64); 
if ForgeCompiled::step(c, 100, 46, f) != c.add(47) { return ForgeCompiled::out(x, f); }
w44 = (*f.add(44) as i64);
{ let u = ForgeCompiled::callee(c.add(47)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d102 as *const () { let r = d102(x, u, f.add(103), 1001i64); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(103), 1001i64); if ForgeCompiled::threw(x) { return 0; } r };
w81 = ((r as u64) as i64);
} else {
*f.add(98) = (1001i64 as u64); if ForgeCompiled::call(c, 100, 47, f) != c.add(48) { return ForgeCompiled::out(x, f); }
w81 = (*f.add(81) as i64);
} }
*f.add(81) = (w81 as u64); *f.add(99) = ((*ForgeCompiled::constants(t).add(16) as i64) as u64); *f.add(100) = ((*ForgeCompiled::constants(t).add(17) as i64) as u64); 
if ForgeCompiled::step(c, 100, 48, f) != c.add(49) { return ForgeCompiled::out(x, f); }
w45 = (*f.add(45) as i64);

if ForgeCompiled::step(c, 100, 49, f) != c.add(50) { return ForgeCompiled::out(x, f); }
w46 = (*f.add(46) as i64);
*((*c.add(50)).table as *mut u64) = w46 as u64;
*((*c.add(51)).table as *mut u64) = (1i64 as i32 as i64) as u64;
*((*c.add(52)).table as *mut u64) = (2i64 as i32 as i64) as u64;
w47 = ((*c.add(53)).table as i64);
w48 = ((*c.add(54)).table as i64);
{ let u = ForgeCompiled::callee(c.add(55)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d104 as *const () { let r = d104(x, u, f.add(103), w47, w48); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64, i64) -> i64>(p)(x, u, f.add(103), w47, w48); if ForgeCompiled::threw(x) { return 0; } r };
} else {
*f.add(47) = (w47 as u64); *f.add(48) = (w48 as u64); if ForgeCompiled::call(c, 100, 55, f) != c.add(56) { return ForgeCompiled::out(x, f); }
} }
w49 = (*((*c.add(56)).table as *mut u64) as i64); *f.add(49) = w49 as u64;
w50 = (*ForgeCompiled::constants(t).add(10) as i64);
w81 = (*((*c.add(58)).table as *mut u64) as i64);
*f.add(50) = (w50 as u64); *f.add(81) = (w81 as u64); 
if ForgeCompiled::step(c, 100, 59, f) != c.add(60) { return ForgeCompiled::out(x, f); }
w51 = (*f.add(51) as i64);
w81 = (*((*c.add(60)).table as *mut u64) as i64);
*f.add(81) = (w81 as u64); 
if ForgeCompiled::step(c, 100, 61, f) != c.add(62) { return ForgeCompiled::out(x, f); }
w52 = (*f.add(52) as i64);
*((*c.add(62)).table as *mut u64) = w52 as u64;
{ let u = ForgeCompiled::callee(c.add(63)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d100 as *const () { let r = d100(x, u, f.add(103), 3i64); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(103), 3i64); if ForgeCompiled::threw(x) { return 0; } r };
w53 = ((r as u64) as i64);
} else {
*f.add(86) = (3i64 as u64); if ForgeCompiled::call(c, 100, 63, f) != c.add(64) { return ForgeCompiled::out(x, f); }
w53 = (*f.add(53) as i64);
} }
*((*c.add(64)).table as *mut u64) = w53 as u64;
w54 = (*((*c.add(65)).table as *mut u64) as i64); *f.add(54) = w54 as u64;
w55 = (*ForgeCompiled::constants(t).add(10) as i64); *f.add(55) = w55 as u64;
w56 = (*((*c.add(67)).table as *mut u64) as i64);
{ let u = ForgeCompiled::target(c.add(68), w56 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(103), w56); if ForgeCompiled::threw(x) { return 0; }
w57 = ((r as u64) as i64);
} else {
*f.add(56) = (w56 as u64); if ForgeCompiled::call(c, 100, 68, f) != c.add(69) { return ForgeCompiled::out(x, f); }
w57 = (*f.add(57) as i64);
} }
*f.add(57) = (w57 as u64); 
if ForgeCompiled::step(c, 100, 69, f) != c.add(70) { return ForgeCompiled::out(x, f); }
w58 = (*f.add(58) as i64);
*((*c.add(70)).table as *mut u64) = w58 as u64;
w59 = (*((*c.add(71)).table as *mut u64) as i64);
*((*c.add(72)).table as *mut u64) = w59 as u64;
w60 = (*((*c.add(73)).table as *mut u64) as i64); *f.add(60) = w60 as u64;
w61 = (*((*c.add(74)).table as *mut u64) as i64); *f.add(61) = w61 as u64;
if (0i64 as u64) > i32::MAX as u64 { *f.add(96) = (0i64 as u64); ForgeCompiled::fault(c, 100, 75, f); return ForgeCompiled::out(x, f); }
w62 = ForgeCompiled::allocate_array(f, 0i64, 8, (*c.add(75)).d);
*f.add(62) = (w62 as u64); 
if ForgeCompiled::step(c, 100, 76, f) != c.add(77) { return ForgeCompiled::out(x, f); }
w63 = (*f.add(63) as i64);
if ForgeCompiled::overrides(c.add(77), w63) {

{ let n = ForgeCompiled::step(c, 100, 77, f);
if n == c.add(79) {
w64 = (*f.add(64) as i64);
break 'b3; }
if n != c.add(78) { return ForgeCompiled::out(x, f); } }
}

if ForgeCompiled::step(c, 100, 78, f) != c.add(79) { return ForgeCompiled::out(x, f); }
w64 = (*f.add(64) as i64);

}
'b5: {

if ForgeCompiled::step(c, 100, 79, f) != c.add(80) { return ForgeCompiled::out(x, f); }
w65 = (*f.add(65) as i64);
*((*c.add(80)).table as *mut u64) = w65 as u64;
w6 = (0i64 as i32 as i64);
if !(w6 < 2i64) { break 'b5; }

'l4: loop {
w67 = (*((*c.add(83)).table as *mut u64) as i64); *f.add(67) = w67 as u64;
w68 = (*ForgeCompiled::constants(t).add(10) as i64); *f.add(68) = w68 as u64;
w69 = ForgeCompiled::allocate(f, 1, (*c.add(85)).d);
*f.add(69) = (w69 as u64); 
if ForgeCompiled::step(c, 100, 86, f) != c.add(87) { return ForgeCompiled::out(x, f); }
w70 = (*f.add(70) as i64);
{ let u = ForgeCompiled::callee(c.add(87)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d105 as *const () { let r = d105(x, u, f.add(103), w70); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(103), w70); if ForgeCompiled::threw(x) { return 0; } r };
w71 = ((r as u64) as i64);
} else {
*f.add(70) = (w70 as u64); if ForgeCompiled::call(c, 100, 87, f) != c.add(88) { return ForgeCompiled::out(x, f); }
w71 = (*f.add(71) as i64);
} }
*f.add(71) = (w71 as u64); 
if ForgeCompiled::step(c, 100, 88, f) != c.add(89) { return ForgeCompiled::out(x, f); }
w72 = (*f.add(72) as i64);
*((*c.add(89)).table as *mut u64) = w72 as u64;
w6 = (w6.wrapping_add(1i64) as i32 as i64);
ForgeCompiled::tick(x, t);
if w6 < 2i64 { continue 'l4; }
break 'b5;
}
}
w73 = (*((*c.add(92)).table as *mut u64) as i64);
w74 = (*ForgeCompiled::constants(t).add(10) as i64);
*f.add(73) = (w73 as u64); *f.add(74) = (w74 as u64); 
if ForgeCompiled::step(c, 100, 94, f) != c.add(95) { return ForgeCompiled::out(x, f); }
w75 = (*f.add(75) as i64);
w76 = ForgeCompiled::allocate(f, 1, (*c.add(95)).d);
*f.add(76) = (w76 as u64); 
if ForgeCompiled::step(c, 100, 96, f) != c.add(97) { return ForgeCompiled::out(x, f); }
w77 = (*f.add(77) as i64);
{ let u = ForgeCompiled::callee(c.add(97)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d105 as *const () { let r = d105(x, u, f.add(103), w77); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(103), w77); if ForgeCompiled::threw(x) { return 0; } r };
w78 = ((r as u64) as i64);
} else {
*f.add(77) = (w77 as u64); if ForgeCompiled::call(c, 100, 97, f) != c.add(98) { return ForgeCompiled::out(x, f); }
w78 = (*f.add(78) as i64);
} }
*f.add(78) = (w78 as u64); 
if ForgeCompiled::step(c, 100, 98, f) != c.add(99) { return ForgeCompiled::out(x, f); }
w79 = (*f.add(79) as i64);
return w79;
}

unsafe fn f114(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d114(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d114(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 14) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(11) = 0;
*f.add(12) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;

if ForgeCompiled::step(c, 3, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w11 = (*f.add(11) as i64);
{ let u = ForgeCompiled::callee(c.add(1)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d88 as *const () { let r = d88(x, u, f.add(14), w11); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(14), w11); if ForgeCompiled::threw(x) { return 0; } r };
w12 = ((r as u64) as i64);
} else {
*f.add(11) = (w11 as u64); if ForgeCompiled::call(c, 3, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w12 = (*f.add(12) as i64);
} }
return w12;
}

unsafe fn f115(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d115(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d115(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 14) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(11) = 0;
*f.add(12) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;

if ForgeCompiled::step(c, 3, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w11 = (*f.add(11) as i64);
{ let u = ForgeCompiled::target(c.add(1), w11 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(14), w11); if ForgeCompiled::threw(x) { return 0; }
w12 = ((r as u64) as i64);
} else {
*f.add(11) = (w11 as u64); if ForgeCompiled::call(c, 3, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w12 = (*f.add(12) as i64);
} }
return w12;
}

unsafe fn f116(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d116(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d116(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 18) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(11) = 0;
*f.add(12) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;

if ForgeCompiled::step(c, 5, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
if 0i64 == 0 { *f.add(15) = (1i64 as u64); *f.add(16) = (0i64 as u64); ForgeCompiled::fault(c, 5, 1, f); return ForgeCompiled::out(x, f); }
w13 = (1i64.wrapping_div(0i64) as i32 as i64);
w14 = (w13.wrapping_add(1i64) as i32 as i64);
*f.add(14) = (w14 as u64); 
if ForgeCompiled::step(c, 5, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
w12 = (*f.add(12) as i64);
return w12;
}

unsafe fn f117(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d117(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d117(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 17) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(11) = 0;
*f.add(12) = 0;
*f.add(13) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;

if ForgeCompiled::step(c, 5, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w13 = 0i64;
{ let u = ForgeCompiled::target(c.add(2), w13 as *mut u64); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(17), w13); if ForgeCompiled::threw(x) { return 0; }
w14 = ((r as u64) as i64);
} else {
*f.add(13) = (w13 as u64); if ForgeCompiled::call(c, 5, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w14 = (*f.add(14) as i64);
} }
*f.add(14) = (w14 as u64); 
if ForgeCompiled::step(c, 5, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
w12 = (*f.add(12) as i64);
return w12;
}

unsafe fn f118(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d118(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d118(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 15) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(11) = 0;
*f.add(12) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;

if ForgeCompiled::step(c, 4, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w11 = (*f.add(11) as i64);
{ let u = ForgeCompiled::callee(c.add(1)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d109 as *const () { let r = d109(x, u, f.add(15), w11); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(15), w11); if ForgeCompiled::threw(x) { return 0; } r };
w13 = ((r as u64) as i64);
} else {
*f.add(11) = (w11 as u64); if ForgeCompiled::call(c, 4, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w13 = (*f.add(13) as i64);
} }
*f.add(13) = (w13 as u64); 
if ForgeCompiled::step(c, 4, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w12 = (*f.add(12) as i64);
return w12;
}

unsafe fn f119(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d119(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d119(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 17) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(11) = 0;
*f.add(12) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;
let mut w13: i64 = 0;
let mut w14: i64 = 0;

if ForgeCompiled::step(c, 5, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
{ let u = ForgeCompiled::callee(c.add(1)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d106 as *const () { let r = d106(x, u, f.add(17), 1i64); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(17), 1i64); if ForgeCompiled::threw(x) { return 0; } r };
w13 = ((r as u64) as i64);
} else {
*f.add(15) = (1i64 as u64); if ForgeCompiled::call(c, 5, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w13 = (*f.add(13) as i64);
} }
w14 = (w13.wrapping_add(1i64) as i32 as i64);
*f.add(14) = (w14 as u64); 
if ForgeCompiled::step(c, 5, 3, f) != c.add(4) { return ForgeCompiled::out(x, f); }
w12 = (*f.add(12) as i64);
return w12;
}

unsafe fn f120(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d120(x, *f.add(3) as *mut ForgeCallee, f, *f.add(5) as i64, *f.add(6) as i64));
}
unsafe fn d120(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, a5: i64, a6: i64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 15) { return 0; }
*f.add(5) = a5 as u64;
*f.add(6) = a6 as u64;
*f.add(11) = 0;
*f.add(12) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = a5;
let mut w7: i64 = 0;
let mut w8: i64 = 0;
let mut w11: i64 = 0;
let mut w12: i64 = 0;

if ForgeCompiled::step(c, 3, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
*f.add(13) = (4i64 as u64); 
if ForgeCompiled::step(c, 3, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w12 = (*f.add(12) as i64);
return w12;
}

unsafe fn f121(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d121(x, *f.add(3) as *mut ForgeCallee, f));
}
unsafe fn d121(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> i64 {
let c = ForgeCompiled::code(t);
let mut turns = 0i32;
'l0: loop {
turns += 1; if turns == 1024 { turns = 0; ForgeCompiled::charge(x, t, 1024); }
continue 'l0;
}
}

unsafe fn f122(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d122(x, *f.add(3) as *mut ForgeCallee, f));
}
unsafe fn d122(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 8) { return 0; }
*f.add(5) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = 0;
let mut w6: i64 = 0;
{ let u = ForgeCompiled::callee(c.add(0)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d121 as *const () { let r = d121(x, u, f.add(8)); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64) -> i64>(p)(x, u, f.add(8)); if ForgeCompiled::threw(x) { return 0; } r };
w6 = ((r as u64) as i64);
} else {
if ForgeCompiled::call(c, 3, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w6 = (*f.add(6) as i64);
} }
*f.add(6) = (w6 as u64); 
if ForgeCompiled::step(c, 3, 1, f) != c.add(2) { return ForgeCompiled::out(x, f); }
w5 = (*f.add(5) as i64);
return w5;
}

unsafe fn f123(c: *mut ForgeInstruction, f: *mut u64) {
let x = *f.add(2) as *mut ForgeContext;
ForgeCompiled::left(x, f, d123(x, *f.add(3) as *mut ForgeCallee, f));
}
unsafe fn d123(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> i64 {
if !ForgeCompiled::enter(x, t, f, 10) { return 0; }
*f.add(5) = 0;
let c = ForgeCompiled::code(t);
let mut w5: i64 = 0;
let mut w6: i64 = 0;
let mut w7: i64 = 0;
{ let u = ForgeCompiled::callee(c.add(0)); let p = ForgeCompiled::direct(u);
if !p.is_null() {
let r = if p == d106 as *const () { let r = d106(x, u, f.add(10), 1i64); if ForgeCompiled::threw(x) { return 0; } r } else { let r = std::mem::transmute::<*const (), unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64) -> i64>(p)(x, u, f.add(10), 1i64); if ForgeCompiled::threw(x) { return 0; } r };
w6 = ((r as u64) as i64);
} else {
*f.add(8) = (1i64 as u64); if ForgeCompiled::call(c, 4, 0, f) != c.add(1) { return ForgeCompiled::out(x, f); }
w6 = (*f.add(6) as i64);
} }
w7 = (w6.wrapping_add(1i64) as i32 as i64);
*f.add(7) = (w7 as u64); 
if ForgeCompiled::step(c, 4, 2, f) != c.add(3) { return ForgeCompiled::out(x, f); }
w5 = (*f.add(5) as i64);
return w5;
}

}
