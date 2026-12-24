import type { Draw } from "@embedts/sdk/display";
import type { HeadingProps } from "./types";

/** Draw the selected heading and source. */
export function Heading(props: HeadingProps): Draw {
  <text x={8} y={4} text={`${props.heading}`} color="#fff" />;
  <text x={46} y={4} text={props.mode} color="#0df" />;
}
