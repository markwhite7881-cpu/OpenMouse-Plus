import { AtkKeyboardHidClient } from "@openmouse/keyboard-protocol/drivers/atk/hid";
import { atkReplyMatches } from "@openmouse/keyboard-protocol/atk";

export function isMad60(device: { vendorId: number; productId: number }) {
  return device.vendorId === 0x373b && device.productId === 0x105d;
}

// The application runs one keyboard operation at a time under withHidOpenLock.
// DuckBread also uses commands outside the ATK package's public method set.
export class Mad60Client extends AtkKeyboardHidClient {
  private pendingCommand: Promise<unknown> = Promise.resolve();

  madCommand(bytes: ArrayLike<number>): Promise<Uint8Array> {
    const request = Array.from(bytes);
    if (!request.length || request.length > 32 || !request.every(b => Number.isInteger(b) && b >= 0 && b <= 255)) {
      return Promise.reject(new Error("Invalid MAD60 report."));
    }
    const frame = new Uint8Array(32);
    frame.set(request);
    const next = this.pendingCommand.then(() => this.transfer(frame));
    this.pendingCommand = next.catch(() => undefined);
    return next;
  }

  private async transfer(frame: Uint8Array): Promise<Uint8Array> {
    await this.open();
    return new Promise((resolve, reject) => {
      const finish = () => {
        clearTimeout(timer);
        this.device.removeEventListener("inputreport", receive);
      };
      const receive = (event: HIDInputReportEvent) => {
        if (event.device !== this.device || event.reportId !== 0 || event.data.byteLength !== 32) return;
        const reply = new Uint8Array(event.data.buffer, event.data.byteOffset, event.data.byteLength);
        if (!atkReplyMatches(frame, reply)) return;
        finish();
        resolve(reply.slice());
      };
      const timer = setTimeout(() => { finish(); reject(new Error("The MAD60 did not confirm the USB request.")); }, 1500);
      this.device.addEventListener("inputreport", receive);
      this.device.sendReport(0, frame).catch(error => { finish(); reject(error); });
    });
  }
}
