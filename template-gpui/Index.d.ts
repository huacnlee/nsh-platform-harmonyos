export function gpuiConnect(dispatch: (message: string) => void, speech: boolean, web: boolean): number;
export function gpuiDisconnect(session: number): void;
export function gpuiWindows(session: number, ids: number[]): void;
export function gpuiEvent(session: number, target: number, phase: string, payload: string): void;
export function gpuiAllow(session: number, target: number, kind: string, value: string): boolean;
