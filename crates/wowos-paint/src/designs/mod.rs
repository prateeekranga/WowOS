//! What each design draws.

mod haze;
mod night;
mod paper;
mod ribbons;
mod ridges;
mod sands;
mod shallows;
mod silk;

use crate::colour::{Lab, hex};
use crate::{Design, Frame, Order, Scene, palettes};

/// The scene of an order that has been settled (see `Order::settled`).
pub fn scene(frame: &Frame, order: &Order) -> Box<dyn Scene> {
    let set = palettes::find(order.design, order.palette);
    let colours: Vec<Lab> = if order.dark { set.dark } else { set.light }.iter().map(|&c| hex(c).turned(f32::from(order.hue))).collect();
    match order.design {
        Design::Haze => Box::new(haze::Haze::new(frame, &colours, order)),
        Design::Ridges => Box::new(ridges::Ridges::new(frame, &colours, order)),
        Design::Silk => Box::new(silk::Silk::new(frame, &colours, order)),
        Design::Paper => Box::new(paper::Paper::new(frame, &colours, order)),
        Design::Ribbons => Box::new(ribbons::Ribbons::new(frame, &colours, order)),
        Design::Night => Box::new(night::Night::new(frame, &colours, order)),
        Design::Shallows => Box::new(shallows::Shallows::new(frame, &colours, order)),
        Design::Sands => Box::new(sands::Sands::new(frame, &colours, order)),
    }
}
