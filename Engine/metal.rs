//! Small typed layer over the Metal bindings.
//!
//! Every wrapper retains its object. Reassigning a field releases the old
//! one, and submitted command buffers keep whatever they reference alive.
use crate::error::{Error, Res};
use core::ops::Deref;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSBundle, NSRange, NSString};
pub use objc2_foundation::ns_string;
pub use objc2_metal::*;
use std::ffi::c_void;
use std::ptr::NonNull;

pub type DeviceRef = ProtocolObject<dyn MTLDevice>;
pub type QueueRef = ProtocolObject<dyn MTLCommandQueue>;
pub type CommandsRef = ProtocolObject<dyn MTLCommandBuffer>;
pub type LibraryRef = ProtocolObject<dyn MTLLibrary>;
pub type FunctionRef = ProtocolObject<dyn MTLFunction>;
pub type TextureRef = ProtocolObject<dyn MTLTexture>;
pub type BufferRef = ProtocolObject<dyn MTLBuffer>;
/// `id<MTLRenderCommandEncoder>`
pub type EncoderRef = ProtocolObject<dyn MTLRenderCommandEncoder>;
pub type ComputeRef = ProtocolObject<dyn MTLComputeCommandEncoder>;
pub type BlitRef = ProtocolObject<dyn MTLBlitCommandEncoder>;

pub type Device = Retained<DeviceRef>;
pub type Queue = Retained<QueueRef>;
pub type Commands = Retained<CommandsRef>;
pub type Library = Retained<LibraryRef>;
pub type Texture = Retained<TextureRef>;
pub type Encoder = Retained<EncoderRef>;
/// `id<MTLRenderPipelineState>`
pub type Pipeline = Retained<ProtocolObject<dyn MTLRenderPipelineState>>;
/// `id<MTLComputePipelineState>`
pub type Kernel = Retained<ProtocolObject<dyn MTLComputePipelineState>>;
pub type DepthState = Retained<ProtocolObject<dyn MTLDepthStencilState>>;

/// A Metal buffer. Equality is identity of the allocation.
#[derive(Clone, Debug)]
pub struct Buffer(pub Retained<BufferRef>);
// SAFETY: Metal resources may be created, referenced and released on any
// thread. Access to the contents goes through raw pointers or unsafe code.
unsafe impl Send for Buffer {}
unsafe impl Sync for Buffer {}
impl Deref for Buffer { type Target = BufferRef; fn deref(&self) -> &BufferRef { &self.0 } }
impl PartialEq for Buffer { fn eq(&self, b: &Buffer) -> bool { Retained::as_ptr(&self.0) == Retained::as_ptr(&b.0) } }
impl Buffer {
    /// Shared storage of `bytes` bytes, zero filled by the system.
    pub fn shared(device: &DeviceRef, bytes: usize) -> Option<Buffer> {
        device.newBufferWithLength_options(bytes, MTLResourceOptions::StorageModeShared).map(Buffer)
    }
    /// Storage only the GPU can reach.
    pub fn private(device: &DeviceRef, bytes: usize) -> Option<Buffer> {
        device.newBufferWithLength_options(bytes, MTLResourceOptions::StorageModePrivate).map(Buffer)
    }
    /// Shared storage initialised with a copy of `data`. None when `data` is empty.
    pub fn with<T: Copy>(device: &DeviceRef, data: &[T]) -> Option<Buffer> {
        if data.is_empty() { return None; }
        // SAFETY: Metal copies exactly the bytes of the live slice.
        unsafe {
            device.newBufferWithBytes_length_options(NonNull::new_unchecked(data.as_ptr() as *mut c_void), size_of_val(data),
                MTLResourceOptions::StorageModeShared).map(Buffer)
        }
    }
    pub fn size(&self) -> usize { self.0.length() }
    pub fn ptr<T>(&self) -> *mut T { self.0.contents().as_ptr() as *mut T }
    /// # Safety
    /// No CPU writer or unfinished GPU command may write these elements meanwhile.
    pub unsafe fn slice<T: Copy>(&self, count: usize) -> &[T] {
        assert!(count * size_of::<T>() <= self.size());
        unsafe { std::slice::from_raw_parts(self.ptr(), count) }
    }
    /// # Safety
    /// The caller must be the only user of these elements, on the CPU and the GPU.
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn slice_mut<T: Copy>(&self, count: usize) -> &mut [T] {
        assert!(count * size_of::<T>() <= self.size());
        unsafe { std::slice::from_raw_parts_mut(self.ptr(), count) }
    }
    /// Copy `data` to element offset `first`. Elements have the size of `T`.
    ///
    /// # Safety
    /// No unfinished GPU command may read the destination.
    pub unsafe fn write<T: Copy>(&self, first: usize, data: &[T]) {
        assert!((first + data.len()) * size_of::<T>() <= self.size());
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), self.ptr::<T>().add(first), data.len()) }
    }
}

pub fn size(width: usize, height: usize, depth: usize) -> MTLSize { MTLSize { width, height, depth } }

/// The shader folder of the application bundle, or `Shaders` in the working directory.
/// A folder shipped with the game, or the one in the working directory.
pub fn resource(folder: &str) -> std::path::PathBuf {
    let bundled = NSBundle::mainBundle().pathForResource_ofType(Some(&NSString::from_str(folder)), None);
    bundled.map_or_else(|| folder.into(), |p| p.to_string().into())
}
pub fn shader_source(name: &str) -> Res<String> {
    let bundled = NSBundle::mainBundle().pathForResource_ofType(Some(ns_string!("Shaders")), None);
    let folder = bundled.map_or_else(|| "Shaders".to_string(), |p| p.to_string());
    std::fs::read_to_string(std::path::Path::new(&folder).join(name))
        .map_err(|e| Error::new(format!("Could not read {folder}/{name}. {e}")))
}

pub fn function(library: &LibraryRef, name: &str) -> Option<Retained<FunctionRef>> {
    library.newFunctionWithName(&NSString::from_str(name))
}
/// A compute pipeline, or None if the function or the device does not support it.
pub fn kernel(device: &DeviceRef, library: &LibraryRef, name: &str) -> Option<Kernel> {
    device.newComputePipelineStateWithFunction_error(&*function(library, name)?).ok()
}

pub fn done(cmd: &CommandsRef) -> bool { cmd.status().0 >= MTLCommandBufferStatus::Completed.0 }
/// Block until `cmd` has finished and report any GPU error.
pub fn finish(cmd: &CommandsRef) -> Res {
    cmd.waitUntilCompleted();
    match cmd.error() { Some(e) => Err(Error::new(e.localizedDescription().to_string())), None => Ok(()) }
}

/// Bindings shared by the vertex stage of render encoders.
///
/// The encoder copies inline bytes at once, and the command buffer retains
/// bound buffers, so none of these outlive their arguments.
pub trait Draw {
    fn vertex_buffer(&self, buffer: Option<&Buffer>, offset: usize, index: usize);
    fn fragment_buffer(&self, buffer: Option<&Buffer>, offset: usize, index: usize);
    fn vertex_bytes<T: Copy>(&self, value: &T, index: usize);
    fn fragment_bytes<T: Copy>(&self, value: &T, index: usize);
    fn fragment_texture(&self, texture: Option<&TextureRef>, index: usize);
    fn triangles(&self, first: usize, count: usize);
    fn triangle_instances(&self, first: usize, count: usize, instances: usize);
    /// Triangles whose corners are named by 32-bit indices.
    fn indexed_triangles(&self, indices: &Buffer, first: usize, count: usize);
}
impl Draw for EncoderRef {
    #[inline] fn vertex_buffer(&self, buffer: Option<&Buffer>, offset: usize, index: usize) {
        unsafe { self.setVertexBuffer_offset_atIndex(buffer.map(|b| &**b), offset, index) }
    }
    #[inline] fn fragment_buffer(&self, buffer: Option<&Buffer>, offset: usize, index: usize) {
        unsafe { self.setFragmentBuffer_offset_atIndex(buffer.map(|b| &**b), offset, index) }
    }
    #[inline] fn vertex_bytes<T: Copy>(&self, value: &T, index: usize) {
        unsafe { self.setVertexBytes_length_atIndex(NonNull::from(value).cast(), size_of::<T>(), index) }
    }
    #[inline] fn fragment_bytes<T: Copy>(&self, value: &T, index: usize) {
        unsafe { self.setFragmentBytes_length_atIndex(NonNull::from(value).cast(), size_of::<T>(), index) }
    }
    #[inline] fn fragment_texture(&self, texture: Option<&TextureRef>, index: usize) {
        unsafe { self.setFragmentTexture_atIndex(texture, index) }
    }
    #[inline] fn triangles(&self, first: usize, count: usize) {
        crate::pass_profile::count(count);
        unsafe { self.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, first, count) }
    }
    #[inline] fn triangle_instances(&self, first: usize, count: usize, instances: usize) {
        crate::pass_profile::count(count * instances);
        unsafe { self.drawPrimitives_vertexStart_vertexCount_instanceCount(MTLPrimitiveType::Triangle, first, count, instances) }
    }
    #[inline] fn indexed_triangles(&self, indices: &Buffer, first: usize, count: usize) {
        unsafe { self.drawIndexedPrimitives_indexCount_indexType_indexBuffer_indexBufferOffset(MTLPrimitiveType::Triangle, count, MTLIndexType::UInt32, indices, first * 4) }
    }
}
/// The same for compute encoders.
pub trait Compute {
    fn buffer(&self, buffer: Option<&Buffer>, offset: usize, index: usize);
    fn bytes<T: Copy>(&self, value: &T, index: usize);
    fn slice<T: Copy>(&self, values: &[T], index: usize);
}
impl Compute for ComputeRef {
    #[inline] fn buffer(&self, buffer: Option<&Buffer>, offset: usize, index: usize) {
        unsafe { self.setBuffer_offset_atIndex(buffer.map(|b| &**b), offset, index) }
    }
    #[inline] fn bytes<T: Copy>(&self, value: &T, index: usize) {
        unsafe { self.setBytes_length_atIndex(NonNull::from(value).cast(), size_of::<T>(), index) }
    }
    #[inline] fn slice<T: Copy>(&self, values: &[T], index: usize) {
        unsafe { self.setBytes_length_atIndex(NonNull::from(&values[0]).cast(), size_of_val(values), index) }
    }
}
pub fn range(location: usize, length: usize) -> NSRange { NSRange { location, length } }
