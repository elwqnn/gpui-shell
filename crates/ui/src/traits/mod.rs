//! Small behavioural traits shared across components.

mod clickable;
mod disableable;
pub mod handlers;
mod styled_ext;
mod toggleable;

pub use clickable::Clickable;
pub use disableable::Disableable;
pub use handlers::{
    ClickHandler, F32Handler, F64Handler, Handler, HoverHandler, MouseDownHandler, StringHandler,
    ToggleHandler, TooltipBuilder, UsizeHandler,
};
pub use styled_ext::StyledExt;
pub use toggleable::{ToggleState, Toggleable};
