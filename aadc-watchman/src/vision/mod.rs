pub mod simulator;

#[cfg(feature = "vision")]
pub mod opencv_detector;

pub use simulator::SimulatedDetector;

#[cfg(feature = "vision")]
pub use opencv_detector::OpenCvDetector;
