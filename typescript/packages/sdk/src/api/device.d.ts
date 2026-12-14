/** Service version is independent of the S31 binary ABI. Transport failures throw; unsupported services return false. */
export function supports(service: string, version: number): Promise<boolean>;
export interface Touch {
  presses: number;
  releases: number;
  pressed: boolean;
  startX: number;
  startY: number;
  endX: number;
  endY: number;
  /** Time of the latest touch edge, wrapping milliseconds. */
  edgeMs: number;
}
/** A new IMU FIFO item or an input/timeout wake. Magnetometer is a latest-value snapshot. */
export interface Motion extends Touch {
  fresh: boolean;
  sequence: number;
  dropped: number;
  pending: number;
  sampleMs: number;
  accelValid: boolean;
  gyroValid: boolean;
  magValid: boolean;
  /** Acceleration in mg, angular rate in degrees/s, magnetic field in µT. */
  ax: number; ay: number; az: number;
  gx: number; gy: number; gz: number;
  mx: number; my: number; mz: number;
  /** App allocations only; excludes image, stack, OS and framebuffer. */
  heapBytes: number;
  peakBytes: number;
}
/** Wait for a touch edge or timeout. Zero means a nonblocking snapshot. */
export function readTouch(timeoutMs: number): Promise<Touch>;
/** Start the bounded stream on first use. The host releases it at STOP. */
export function readMotion(timeoutMs: number): Promise<Motion>;
export function buttonPressed(pin: number): Promise<boolean>;
export function feedback(): Promise<boolean>;
export function tone(hz: number, durationMs: number): Promise<boolean>;
/** Photo operations are restricted to the system album app. */
export function listPhotos(directory: string): Promise<string[]>;
export function drawPhoto(directory: string, name: string, x: number, y: number, width: number, height: number): Promise<boolean>;
export function removePhoto(directory: string, name: string): Promise<boolean>;

/** Latest device state. This is a low-frequency JSON query, not a FIFO read. */
export interface HardwareSnapshot {
  /** IMU, magnetometer, gauge, buttons, LED and haptics (bits 0..5). */
  available: number;
  /** Accel, gyro, temperature, time, magnetometer, gauge and buttons (bits 0..6). */
  valid: number;
  accel: number[];
  gyro: number[];
  magnetic: number[];
  temperature: number;
  sensor_time: number;
  imu_status: number;
  magnet_status: number;
  magnet_state: number;
  voltage_mv: number;
  current_ma: number;
  soc: number;
  charging: number;
  button_pins: number[];
  button_pressed: number[];
}
export function hardwareSnapshot(): Promise<HardwareSnapshot>;
/** Missing and non-string launcher arguments produce the empty string. */
export function getStringArg(name: string): Promise<string>;
/** A packed RGB value, with a 24-bit fallback. */
export function getRgbArg(name: string, fallback: number): Promise<number>;
