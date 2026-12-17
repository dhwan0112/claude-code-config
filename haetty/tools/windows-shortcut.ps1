if (-not ("HaettyShortcut" -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class HaettyShortcut {
    [StructLayout(LayoutKind.Sequential, Pack = 4)]
    struct PropertyKey { public Guid Fmtid; public uint Pid; }

    [StructLayout(LayoutKind.Explicit, Size = 24)]
    struct PropVariant { [FieldOffset(0)] public ushort Vt; [FieldOffset(8)] public IntPtr Ptr; }

    [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPropertyStore {
        void GetCount(out uint count);
        void GetAt(uint index, out PropertyKey key);
        void GetValue(ref PropertyKey key, out PropVariant value);
        void SetValue(ref PropertyKey key, ref PropVariant value);
        void Commit();
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
    static extern void SHGetPropertyStoreFromParsingName(string path, IntPtr bindContext, int flags, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out IPropertyStore store);

    [DllImport("ole32.dll")]
    static extern int PropVariantClear(ref PropVariant value);

    const ushort VtLpwstr = 31;
    static readonly Guid StoreIid = new Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99");

    static PropertyKey AppIdKey() {
        return new PropertyKey { Fmtid = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"), Pid = 5 };
    }

    static IPropertyStore Open(string path, int flags) {
        Guid iid = StoreIid;
        IPropertyStore store;
        SHGetPropertyStoreFromParsingName(path, IntPtr.Zero, flags, ref iid, out store);
        return store;
    }

    public static void SetAppId(string path, string id) {
        IPropertyStore store = Open(path, 2);
        PropertyKey key = AppIdKey();
        PropVariant value = new PropVariant { Vt = VtLpwstr, Ptr = Marshal.StringToCoTaskMemUni(id) };
        try {
            store.SetValue(ref key, ref value);
            store.Commit();
        } finally {
            PropVariantClear(ref value);
            Marshal.ReleaseComObject(store);
        }
    }

    public static string GetAppId(string path) {
        IPropertyStore store = Open(path, 0);
        PropertyKey key = AppIdKey();
        PropVariant value;
        try {
            store.GetValue(ref key, out value);
            string id = value.Vt == VtLpwstr ? Marshal.PtrToStringUni(value.Ptr) : null;
            PropVariantClear(ref value);
            return id;
        } finally {
            Marshal.ReleaseComObject(store);
        }
    }
}
'@
}

function Set-HaettyShortcutAppId([string]$Path, [string]$AppId) { [HaettyShortcut]::SetAppId($Path, $AppId) }
function Get-HaettyShortcutAppId([string]$Path) { [HaettyShortcut]::GetAppId($Path) }
