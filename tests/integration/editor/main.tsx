import { open } from "@embedts/sdk/display";
import { Dashboard } from "./pages/Dashboard";

export async function main() {
  const screen = open();
  try {
    await screen.frame("#081020", frame => {
      frame.fillRect(0, 0, 120, 32, "#123");
      <Dashboard heading={270} />;
    });
  } finally {
    screen.close();
  }
}
