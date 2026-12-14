use dioxus::prelude::*;

/// How the budget is going, shown as the moon mascot's face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    /// On track: spending is in step with the month.
    Happy,
    /// Spending faster than the month is passing.
    Careful,
    /// The budget is used up.
    Worried,
    /// No budget yet.
    Sleepy,
}

/// A friendly full-moon face. Pure SVG, so it scales and follows the theme.
#[component]
pub fn MoonMood(mood: Mood, #[props(default = 96)] size: u32) -> Element {
    let class = match mood {
        Mood::Happy => "moon-mood moon-mood--happy",
        Mood::Careful => "moon-mood moon-mood--careful",
        Mood::Worried => "moon-mood moon-mood--worried",
        Mood::Sleepy => "moon-mood moon-mood--sleepy",
    };
    rsx! {
        svg {
            class: "{class}",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 100 100",
            "aria-hidden": "true",
            // Soft glow and the moon itself
            circle { cx: "50", cy: "52", r: "46", fill: "#f4e8d0", opacity: ".45" }
            circle { cx: "50", cy: "52", r: "38", fill: "#fbf3df", stroke: "#e4cf9f", stroke_width: "2" }
            // Craters
            circle { cx: "30", cy: "36", r: "5", fill: "#efe0bd" }
            circle { cx: "70", cy: "72", r: "4", fill: "#efe0bd" }
            circle { cx: "74", cy: "38", r: "2.6", fill: "#efe0bd" }
            // Cheeks
            ellipse { cx: "33", cy: "61", rx: "6", ry: "4", fill: "#f5cbdb" }
            ellipse { cx: "67", cy: "61", rx: "6", ry: "4", fill: "#f5cbdb" }
            {face(mood)}
        }
    }
}

fn face(mood: Mood) -> Element {
    let ink = "#4a3a2c";
    match mood {
        Mood::Happy => rsx! {
            // ^ ^ eyes and a big smile
            path { d: "M34 50q5-6 10 0M56 50q5-6 10 0", fill: "none", stroke: ink, stroke_width: "3", stroke_linecap: "round" }
            path { d: "M41 63q9 9 18 0", fill: "none", stroke: ink, stroke_width: "3", stroke_linecap: "round" }
        },
        Mood::Careful => rsx! {
            circle { cx: "39", cy: "50", r: "3.4", fill: ink }
            circle { cx: "61", cy: "50", r: "3.4", fill: ink }
            path { d: "M43 66q3.5-3 7 0t7 0", fill: "none", stroke: ink, stroke_width: "3", stroke_linecap: "round" }
            // A little sweat drop
            path { d: "M76 40q4 6 0 8q-4-2 0-8z", fill: "#bcd6e4" }
        },
        Mood::Worried => rsx! {
            path { d: "M33 43l9 3M67 43l-9 3", fill: "none", stroke: ink, stroke_width: "2.6", stroke_linecap: "round" }
            circle { cx: "39", cy: "52", r: "3.4", fill: ink }
            circle { cx: "61", cy: "52", r: "3.4", fill: ink }
            path { d: "M42 69q8-7 16 0", fill: "none", stroke: ink, stroke_width: "3", stroke_linecap: "round" }
        },
        Mood::Sleepy => rsx! {
            path { d: "M34 51q5 4 10 0M56 51q5 4 10 0", fill: "none", stroke: ink, stroke_width: "3", stroke_linecap: "round" }
            circle { cx: "50", cy: "65", r: "3", fill: ink, opacity: ".8" }
            text { x: "74", y: "26", font_size: "13", font_weight: "700", fill: "#8a9a6e", "z" }
            text { x: "83", y: "16", font_size: "9", font_weight: "700", fill: "#8a9a6e", "z" }
        },
    }
}
