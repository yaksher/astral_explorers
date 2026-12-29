// Shared by the untimed dispatch host and the Metal kernel. SI, L0 = 1 m.
struct Input {
    float ma, mb, k, damping, onset, cap, failure, diameter, speed;
    int mode, ticks, subdivisions, exact, reverse, budget;
};

struct Output {
    float q, v, set, plastic, projection, viscous, numerical, fracture, contact;
    float yieldTime, capTime, peakTime, peak, unloadTime, breakTime, hitTime, hitImpulse;
    float elapsed, brokenDuration;
    int status, segments, hits;
};
