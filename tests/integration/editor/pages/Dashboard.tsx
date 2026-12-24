import type { Draw } from "@embedts/sdk/display";
import { Heading } from "../components/Heading";

export function Dashboard(props: { heading: number }): Draw {
  <Heading heading={props.heading} mode="live" />;
}
