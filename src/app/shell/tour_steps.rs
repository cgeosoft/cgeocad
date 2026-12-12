//! The steps of the welcome tour (`tour.rs`): their texts, their
//! screenshots and the area of each screenshot that shows.

pub(crate) struct Step {
    pub title: &'static str,
    pub intro: &'static str,
    pub points: &'static [&'static str],
    pub image: &'static [u8],
    /// The area of the screenshot that the step shows: left, top, width and
    /// height in pixels. The width is 1.6 times the height.
    pub crop: [u16; 4],
}

macro_rules! shot {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/tour/", $name, ".jpg"))
    };
}

/// The areas of a screenshot of 1200 x 750 pixels.
const FULL: [u16; 4] = [0, 0, 1200, 750];
/// The left panel and a part of the 3D view, from the top.
const LEFT_TOP: [u16; 4] = [0, 30, 720, 450];
/// The left panel and a part of the 3D view, to the bottom.
const LEFT_BOTTOM: [u16; 4] = [0, 300, 720, 450];
/// The right panel and a part of the 3D view, from the top.
const RIGHT_TOP: [u16; 4] = [480, 30, 720, 450];
/// The right panel and a part of the 3D view, to the bottom.
const RIGHT_BOTTOM: [u16; 4] = [480, 300, 720, 450];

pub(crate) const WELCOME: Step = Step {
    title: "Welcome to CgeoCAD",
    intro: "View and change OpenSCAD models. OpenSCAD does the geometry in the background.",
    points: &[
        "The start page makes a new project or a new model, opens a file, or opens an example.",
        "In the 3D view, left drag orbits, right drag pans and the wheel zooms. The tab strips at the left and the right edge open the tabs.",
    ],
    image: shot!("1-welcome"),
    crop: [240, 50, 800, 500],
};

const PRINT: [Step; 4] = [
    Step {
        title: "Change the parameters",
        intro: "The Parameters tab at the left shows the values of the model that you can change.",
        points: &[
            "The model builds again when you change a value. A dot marks a changed value. The arrow sets it back.",
            "The list at the top keeps named sets of values. The disk button saves the selected set.",
            "The bar at the bottom of the tab has the size of the model, Build and Export 3MF.",
        ],
        image: shot!("2-customizer"),
        crop: LEFT_TOP,
    },
    Step {
        title: "See the parts",
        intro: "CgeoCAD finds the parts of the model. The Parts tab at the left shows them.",
        points: &[
            "Part colors gives each part a different color. Explode moves the parts apart.",
            "Section, at the top right of the 3D view, cuts the view.",
            "Click a part to select it. The Part card at the right shows its size and its color.",
        ],
        image: shot!("5-parts"),
        crop: LEFT_TOP,
    },
    Step {
        title: "Prepare the print",
        intro: "The Optimize tab at the right puts the parts on the bed of your printer. Press O to open it.",
        points: &[
            "CgeoCAD puts each part on its best face. You can also click the face that goes on the bed.",
            "The print fixes change the mesh for the print: teardrop holes, hole size, bridges, chamfers and brims. The info button of a fix tells what it does.",
            "A part that is too large for the bed has a split button.",
        ],
        image: shot!("6-slice"),
        crop: RIGHT_TOP,
    },
    Step {
        title: "Export",
        intro: "Export 3MF, at the bottom of the Parameters tab and of the Optimize tab, writes the print plate for your slicer.",
        points: &[
            "The arrow opens the other exports: STL of the plate, STL and STEP of the model as built. Each name tells what the file has.",
            "Before the export, look at the size of the model in the bar at the bottom, and at the open edges in the status bar.",
            "The Model menu has the same exports in all tabs.",
        ],
        image: shot!("4-export"),
        crop: RIGHT_BOTTOM,
    },
];

const FURNITURE: [Step; 4] = [
    Step {
        title: "Projects and objects",
        intro: "A project file (.cgeocad) keeps your models, their places and their values. The Project tab at the left shows the project.",
        points: &[
            "The Objects list has the models, the meshes and the boxes of the project. Click an object to select it. The eye of a row hides it. Show all shows all objects.",
            "Add object adds a file, a box, a new model or a template of a plugin. Duplicate copies the selected object. The Object card at the right has its place and its turn.",
            "The menu bar tells the state next to the name of the project: Saved, or Changes not in the file. Edit > Undo takes a change back.",
        ],
        image: shot!("14-project"),
        crop: LEFT_TOP,
    },
    Step {
        title: "Plugins",
        intro: "A plugin adds furniture (racks of slotted angle, cabinets, cut plans, prices) or changes shapes (Sculpt). The start page has templates, for example Storage rack.",
        points: &[
            "A model that uses a plugin shows a notice with Include. A project asks one time for all its models.",
            "A plugin adds tabs at the right edge, for example Beams. This tab shows the raw beams to buy and the pieces to cut.",
            "Cutting plan opens a window with the cuts. Save PDF writes the plan for the workshop.",
        ],
        image: shot!("12-beams"),
        crop: [480, 250, 720, 450],
    },
    Step {
        title: "Parts list and checks",
        intro: "A model of a plugin, or a model that uses the CgeoCAD library, names its parts. The Parts tab and the Checks tab at the left show them.",
        points: &[
            "The Parts list has the groups Buy, Cut, Print and Own. Click a row to select its parts in the 3D view.",
            "The Checks tab has the warnings and the notes of the model. A red dot on its icon tells that the model has warnings.",
            "Click a part of a unit, for example a bay of a rack, to change the unit in the Unit card at the right.",
        ],
        image: shot!("11-marks"),
        crop: LEFT_BOTTOM,
    },
    Step {
        title: "Prices",
        intro: "The Prices tab of the price list plugin gives the prices of the parts to buy and the totals.",
        points: &[
            "Each item has a state: set, proposed, old or missing. A missing price does not count as 0.",
            "A long text in a table ends with \"…\": point to the row to read it. Show full table opens all columns in a window.",
            "The prices are in prices.yml files on your computer. CgeoCAD sends no prices or parts lists to a shop.",
        ],
        image: shot!("13-prices"),
        crop: [480, 110, 720, 450],
    },
];

pub(crate) const MORE: Step = Step {
    title: "More to try",
    intro: "You are ready to start. These things help later.",
    points: &[
        "The Render tab at the right makes a photo of the model. Press R to open it.",
        "The gear at the bottom of the left tab strip opens the settings. A change saves itself and has Undo. CgeoCAD needs an OpenSCAD development snapshot with Manifold.",
        "Help > About and shortcuts lists all keys. Help > Welcome tour shows this tour again.",
        "An AI agent can change the model in the open window through MCP. You see each change.",
    ],
    image: shot!("10-menu"),
    crop: [0, 0, 720, 450],
};

pub(crate) const CONNECT: Step = Step {
    title: "Connect an agent",
    intro: "Add CgeoCAD to your MCP client. The tool calls go to the open window.",
    points: &[],
    image: shot!("9-connect"),
    crop: FULL,
};

/// The way through the tour that the user selects at the first step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Print,
    Furniture,
}

impl Way {
    pub fn name(self) -> &'static str {
        match self {
            Way::Print => "Print a part",
            Way::Furniture => "Design furniture",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Way::Print => "Change a model and export it for a print",
            Way::Furniture => "Racks and cabinets, cut plans and prices",
        }
    }

    pub fn other(self) -> Way {
        match self {
            Way::Print => Way::Furniture,
            Way::Furniture => Way::Print,
        }
    }

    pub fn steps(self) -> &'static [Step] {
        match self {
            Way::Print => &PRINT,
            Way::Furniture => &FURNITURE,
        }
    }

    /// The number of pages of the tour on this way: the welcome page, the
    /// steps and the last page.
    pub fn pages(self) -> usize {
        self.steps().len() + 2
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/tour_steps.rs"]
mod tests;
