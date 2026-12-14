import { open, type Info, type Screen } from "@embedts/sdk/display";

function width(info: Info): number { return info.width; }
function height(info: { height: number }): number { return info.height; }
function close(screen: Screen): void { screen.close(); }

export async function main(): Promise<number> {
  const old = open();
  const alias = old;
  close(alias);
  const next = open();
  old.close();
  try {
    next.begin();
    await next.present();
    const info = next.info();
    if (info.bpp !== 16 || info.framebuffer_count !== 1) throw new Error("unexpected display");
    return width(next.info()) + height(info);
  } finally {
    next.close();
  }
}
