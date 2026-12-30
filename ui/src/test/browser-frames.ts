/** Wait for the browser to draw `count` frames: the layout settles, and the observers report. */
export async function frames(count = 3): Promise<void> {
  for (let index = 0; index < count; index += 1)
    await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()))
}
