//! An invented world for the real library. It plays a plan: when which system says what, when somebody
//! sets the clock, holds the database, stops the program or kills it. The time is invented, so a day passes in
//! a moment. The database, the flowchart and the sudden deaths are real.
//!
//! It does not know what is right. That is what the judge is for, in another language.
//!
//! `world FOLDER` plays `FOLDER/plan.json`. When the plan kills it, somebody has to start it again. `world --words` tells what
//! the words in the answers mean.
mod ask;
mod changes;
mod life;
mod plan;
mod stage;

use plan::Plan;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(folder) = std::env::args().nth(1) else {
        eprintln!("world FOLDER");
        return ExitCode::from(2);
    };
    if folder == "--words" {
        println!("{}", footprint_etl::legend());
        return ExitCode::SUCCESS;
    }
    // A text from outside does not get onto the screen either.
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        if panic.payload().downcast_ref::<String>().is_none_or(|text| !text.contains("hunter2")) {
            usual(panic);
        }
    }));
    match play(Path::new(&folder)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}

fn play(folder: &Path) -> Result<(), String> {
    let text = std::fs::read(folder.join("plan.json")).map_err(|e| format!("no plan: {e}"))?;
    let plan: Plan = serde_json::from_slice(&text).map_err(|e| format!("the plan cannot be read: {e}"))?;
    let last = life::lives(folder, &plan)?;
    ask::answer_all(folder, &plan, &plan.settings[last])
}
