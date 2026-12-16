# Run the tests that open the settings window, on a separate invisible desktop.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$json = cargo test --manifest-path "$root\Cargo.toml" -p hidra-settings --test single --no-run --message-format=json 2>$null | ConvertFrom-Json
$exe = ($json | Where-Object { $_.executable -and $_.target.name -eq 'single' }).executable
if (-not $exe) { throw 'The test did not build.' }
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class HiddenDesktop {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct SI { public int cb; public string r, desktop, title; public int x, y, w, h, cx, cy, fill, flags; public short show, r2; public IntPtr r3, i, o, e; }
    [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr process, thread; public int pid, tid; }
    [DllImport("user32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateDesktopW(string n, IntPtr d, IntPtr m, int f, uint access, IntPtr sa);
    [DllImport("user32")] static extern bool CloseDesktop(IntPtr d);
    [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CreateProcessW(string app, string cmd, IntPtr a, IntPtr b, bool inherit, int flags, IntPtr env, string dir, ref SI si, out PI pi);
    [DllImport("kernel32")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
    [DllImport("kernel32")] static extern bool GetExitCodeProcess(IntPtr h, out uint code);
    public static uint Run(string cmd) {
        var d = CreateDesktopW("hidra-test", IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
        if (d == IntPtr.Zero) throw new System.ComponentModel.Win32Exception();
        try {
            var si = new SI { desktop = "hidra-test" }; si.cb = Marshal.SizeOf(si);
            PI pi; uint code;
            if (!CreateProcessW(null, cmd, IntPtr.Zero, IntPtr.Zero, false, 0x08000000, IntPtr.Zero, null, ref si, out pi)) throw new System.ComponentModel.Win32Exception();
            WaitForSingleObject(pi.process, 90000);
            GetExitCodeProcess(pi.process, out code);
            return code;
        } finally { CloseDesktop(d); }
    }
}
'@
$log = "$root\target\test-window.log"
$code = [HiddenDesktop]::Run("cmd /c `"`"$exe`" --ignored --nocapture > `"$log`" 2>&1`"")
Get-Content $log
exit $code
