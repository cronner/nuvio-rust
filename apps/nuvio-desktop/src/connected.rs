use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Preferences {
    pub library: bool,
    pub resolve: bool,
    pub premiumize_app_id: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Preview {
    pub enabled: bool,
    pub key: String,
    pub hover: bool,
    pub drag: bool,
    pub keyboard: bool,
    pub count: u8,
    pub size: u8,
}
impl Default for Preview {
    fn default() -> Self {
        Self {
            enabled: false,
            key: String::new(),
            hover: true,
            drag: true,
            keyboard: true,
            count: 5,
            size: 100,
        }
    }
}
