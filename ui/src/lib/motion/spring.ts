/**
 * A damped spring that chases a target value. Used where an animation must stay interruptible:
 * retargeting mid-flight keeps the current velocity, so motion never jumps.
 *
 * `response` is roughly the time to settle in seconds; `damping` of 1 settles without overshoot,
 * lower values bounce.
 */
export class Spring {
  value: number;
  target: number;
  velocity = 0;
  private readonly stiffness: number;
  private readonly friction: number;

  constructor(initial: number, response = 0.3, damping = 1) {
    this.value = initial;
    this.target = initial;
    const omega = (2 * Math.PI) / response;
    this.stiffness = omega * omega;
    this.friction = 2 * damping * omega;
  }

  /** Jumps to a value with no animation. */
  snap(value: number): void {
    this.value = value;
    this.target = value;
    this.velocity = 0;
  }

  /** Advances by `dt` seconds. Returns true while still moving. */
  step(dt: number): boolean {
    // Small fixed sub-steps keep the integration stable if a frame is late.
    let remaining = Math.min(dt, 0.064);
    while (remaining > 0) {
      const h = Math.min(remaining, 0.004);
      const accel = this.stiffness * (this.target - this.value) - this.friction * this.velocity;
      this.velocity += accel * h;
      this.value += this.velocity * h;
      remaining -= h;
    }
    if (Math.abs(this.target - this.value) < 0.0005 && Math.abs(this.velocity) < 0.005) {
      this.value = this.target;
      this.velocity = 0;
      return false;
    }
    return true;
  }
}
