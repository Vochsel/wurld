// The script host is plain JavaScript shared with Node (crates/wurld-script/js/host.js).
declare module '*/wurld-script/js/host.js' {
  export interface ScriptWhere {
    file: string
    line: number
    column: number
    message: string
  }
  export type ScriptOutcome =
    | { ok: true; graph: unknown; lines: Record<string, { file: string; line: number; column: number }>; files: string[] }
    | { ok: false; error: ScriptWhere }
  export class ScriptHost {
    constructor(options: { wurld: string; harden?: string; math?: Record<string, (a: number, b: number) => number> | null })
    init(): Promise<void>
    run(entry: string, read: (path: string) => string | undefined | Promise<string | undefined>): Promise<ScriptOutcome>
  }
}
