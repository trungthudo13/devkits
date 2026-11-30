//! Application rules and use cases. No UI types or native dialogs.
pub mod cryptographic;
pub mod documents;
pub mod env_diff;
pub mod keygen;
pub mod password;
pub mod pdf;
pub mod qr;
pub mod regex;
pub mod text_diff;
pub use documents::*;
pub use password::{password, passwords, PasswordOptions};
pub use qr::qr_png;

pub mod base64;
