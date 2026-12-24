/** Angles and temperature in tenths, load in hundredths of g, humidity in percent.
 * Heading is an uncalibrated horizontal magnetic angle, not true north. */
export function snapshot(): Promise<{
  imu: boolean; roll: number; pitch: number; load: number; yawRate: number;
  mag: boolean; heading: number; climate: boolean; temp: number; rh: number;
}>;
