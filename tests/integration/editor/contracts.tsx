// Type-only checks. This file is not imported by the device entry.
import type { Frame, Screen } from "@embedts/sdk/display";
import { Heading } from "./components/Heading";

function backing(frame: Frame) {
  frame.fillRect(0, 0, 120, 32, "#123");
}

function Header() {
  return <view><label key="title" text="Menu" /></view>;
}

function ResetSensor(): void {}

async function verify(screen: Screen) {
  <Header />;
  // @ts-expect-error A lease cannot substitute for a borrowed frame.
  backing(screen);
  await screen.present(<scene clear="#000"><rect width={10} height={10} fill="#fff" /></scene>);
  await screen.frame("#000", frame => {
    backing(frame);
    <Heading heading={30} mode="replay" />;
    // @ts-expect-error A business function returning void is not a tag.
    <ResetSensor />;
    // @ts-expect-error Heading must be numeric.
    <Heading heading="north" mode="live" />;
    // @ts-expect-error Source mode is required.
    <Heading heading={30} />;
    // @ts-expect-error Unknown props are rejected.
    <Heading heading={30} mode="live" extra={1} />;
    // @ts-expect-error A frame cannot acquire the display.
    frame.begin("#000");
    // @ts-expect-error A frame cannot schedule a nested frame.
    frame.frame("#000", () => {});
    // @ts-expect-error A frame cannot submit the display.
    frame.present();
    // @ts-expect-error A frame cannot release the display.
    frame.close();
  });
  // @ts-expect-error The drawing callback must complete synchronously.
  await screen.frame("#000", async () => {});
}
