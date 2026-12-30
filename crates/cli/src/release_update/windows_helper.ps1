$ErrorActionPreference = 'Stop'
$temporary = $env:KAKOI_UPGRADE_TEMP
try {
    $parent = [int]$env:KAKOI_UPGRADE_PARENT_PID
    # The installed kakoi.exe must exit before Windows Installer replaces it.
    while (Get-Process -Id $parent -ErrorAction SilentlyContinue) {
        Start-Sleep -Milliseconds 100
    }
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class KakoiInstaller {
    [DllImport("msi.dll", EntryPoint="MsiInstallProductW", CharSet=CharSet.Unicode)]
    public static extern uint Install(string packagePath, string commandLine);
    [DllImport("msi.dll", EntryPoint="MsiSetInternalUI")]
    public static extern uint SetUI(uint level, IntPtr window);
}
'@
    $level = if ($env:KAKOI_UPGRADE_INTERACTIVE -eq '1') { 3 } else { 2 }
    [void][KakoiInstaller]::SetUI($level, [IntPtr]::Zero)
    $properties = 'INSTALLFOLDER="' + $env:KAKOI_UPGRADE_ROOT + '" ADDLOCAL=' +
        $env:KAKOI_UPGRADE_FEATURE + ' REBOOT=ReallySuppress MSIRESTARTMANAGERCONTROL=Disable'
    $code = [KakoiInstaller]::Install($env:KAKOI_UPGRADE_MSI, $properties)
    switch ($code) {
        0 { [Console]::Out.WriteLine("Kakoi $env:KAKOI_UPGRADE_TAG installed. The MSI is unsigned."); break }
        3010 { [Console]::Out.WriteLine('Windows Installer will finish the Kakoi upgrade after a restart.'); break }
        1602 { [Console]::Error.WriteLine('Windows Installer upgrade cancelled; the previous version remains installed.'); break }
        1618 { [Console]::Error.WriteLine('Another Windows Installer operation is active; retry when it finishes.'); break }
        default { [Console]::Error.WriteLine("Windows Installer failed ($code); close running Kakoi processes and retry."); break }
    }
} catch {
    [Console]::Error.WriteLine("Windows Installer upgrade could not start: $($_.Exception.Message)")
} finally {
    Remove-Item -LiteralPath $temporary -Recurse -Force -ErrorAction SilentlyContinue
}
