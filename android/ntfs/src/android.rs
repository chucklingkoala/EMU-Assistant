use super::access;
use jni::objects::{JByteArray, JObject, JString, JValue};
use jni::sys::{jlong, jstring};
use jni::JNIEnv;
use std::io::{self, Read, Seek, SeekFrom};
use std::panic::{catch_unwind, AssertUnwindSafe};

struct Partition<'a, 'b> {
    env: &'a mut JNIEnv<'b>,
    source: JObject<'b>,
    pos: u64,
    length: u64,
}

impl Seek for Partition<'_, '_> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let next = match from {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
            SeekFrom::End(d) => self.length.checked_add_signed(d),
        };
        self.pos = next.filter(|p| *p <= self.length)
            .ok_or_else(|| io::Error::other("Seek outside partition"))?;
        Ok(self.pos)
    }
}

impl Read for Partition<'_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = buf.len().min(65536).min((self.length - self.pos) as usize);
        if len == 0 { return Ok(0); }
        let result = self.env.call_method(&self.source, "readAt", "(JI)[B",
            &[JValue::Long(self.pos as i64), JValue::Int(len as i32)])
            .and_then(|r| r.l()).map_err(io::Error::other)?;
        let array = self.env.auto_local(JByteArray::from(result));
        let data = self.env.convert_byte_array(&array).map_err(io::Error::other)?;
        if data.len() != len { return Err(io::Error::other("Short partition read")); }
        buf[..len].copy_from_slice(&data);
        self.pos += len as u64;
        Ok(len)
    }
}

#[no_mangle]
pub extern "system" fn Java_com_chucklingkoala_emuassistant_usb_NtfsVolume_access<'local>(
    mut env: JNIEnv<'local>, source: JObject<'local>, length: jlong, path: JString<'local>,
    limit: jlong, output: JObject<'local>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> anyhow::Result<jstring> {
        let path: String = env.get_string(&path)?.into();
        let mut disk = Partition { env: &mut env, source, pos: 0, length: length.try_into()? };
        let result = access(&mut disk, &path, u64::try_from(limit).ok(), output.is_null(), |disk, chunk| {
            let bytes = disk.env.auto_local(disk.env.byte_array_from_slice(chunk)?);
            disk.env.call_method(&output, "write", "([B)V", &[JValue::Object(&bytes)])?;
            Ok(())
        })?;
        Ok(env.new_string(result)?.into_raw())
    }));
    let message = match result {
        Ok(Ok(value)) => return value,
        Ok(Err(e)) => e.to_string(),
        Err(_) => "Unable to parse NTFS metadata".into(),
    };
    if !env.exception_check().unwrap_or(true) {
        let _ = env.throw_new("java/io/IOException", message);
    }
    std::ptr::null_mut()
}
