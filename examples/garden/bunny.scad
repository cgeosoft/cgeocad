// A sitting rabbit in the pose of the Stanford bunny, the test model of 3D
// scans and of 3D printers. The model makes it from spheres and hulls. The
// sculpt steps of the object blend the parts into one soft body and give the
// surface the bumps of a scan.

use <cgeocad/core.scad>

/* [Size] */
// Length from the tail to the nose
length = 60; // [30:1:200]

/* [Pose] */
ear_length = 26; // [12:1:40]
// Tilt of the ears to the back, in degrees
ear_tilt = 15; // [-10:1:40]
// Turn of the head to the side, in degrees
head_turn = 0; // [-30:1:30]

/* [Hidden] */
$fn = 48;
k = length / 66;

// An ellipsoid: a sphere of radius r, scaled by s, at p.
module blob(p, r, s = [1, 1, 1]) {
    translate(p) scale(s) sphere(r);
}

module body() {
    hull() {
        blob([-8, 0, 22], 22, [1.05, 0.9, 0.95]);
        blob([14, 0, 18], 15, [1, 0.85, 1.1]);
    }
    // The neck.
    hull() {
        blob([18, 0, 26], 10);
        blob([25, 0, 34], 8);
    }
}

// The head turns about the top of the neck.
module turned() {
    translate([22, 0, 30]) rotate([0, 0, head_turn]) translate([-22, 0, -30]) children();
}

module head() {
    turned() {
        blob([28, 0, 38], 11, [1.25, 0.85, 0.9]);
        blob([36, 0, 34.5], 6, [1.1, 0.95, 0.85]);
    }
}

module ear(side) {
    base = [23, side * 4.5, 44];
    translate(base) rotate([side * -14, -ear_tilt, side * 6]) hull() {
        scale([0.55, 1, 1]) sphere(3.8);
        translate([-3, side * 1.5, ear_length]) scale([0.45, 1, 1.6]) sphere(4.5);
    }
}

module ears() {
    turned() {
        ear(1);
        ear(-1);
    }
}

module tail() {
    blob([-31, 0, 19], 5.5);
}

// The feet stand on z = 0 with a flat base, so that the rabbit prints
// without supports. The cut is inside the part: a part inside a boolean of
// the model has no mesh of its own for a sculpt step.
module feet() {
    intersection() {
        for (side = [-1, 1]) {
            hull() {
                blob([-10, side * 10, 6], 8, [1, 0.8, 0.8]);
                blob([10, side * 11, 4], 5);
            }
            blob([23, side * 6, 3.5], 4.5, [1.4, 1, 0.8]);
        }
        translate([-100, -100, 0]) cube(200);
    }
}

scale(k) {
    cgeocad_part("Body") body();
    cgeocad_part("Head") head();
    cgeocad_part("Ears") ears();
    cgeocad_part("Tail") tail();
    cgeocad_part("Feet") feet();
}
