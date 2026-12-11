// The painter's texture uploads (vk_paint.cpp upload, pixels, give_set, reap: cut) over a model of Vulkan and memory,
// coherent and not: the GPU sees the bytes (a dirty rect alone for a kept texture), failures stay retryable, and what is
// let go lives through every present of present_image's ring still in flight (or past the timeline with no window).
#include <vulkan/vulkan.h>
#include "self_run.h"
#include "source_text.h"
#include "settings_stand_in.h"
#include "std_all.h"
static void require(bool ok, const char* why) {
    if (!ok) { std::fprintf(stderr, "FAIL: %s\n", why); std::exit(1); }
}
using VmaAllocation = void*;
using Col = uint32_t;
enum class Format { kAlpha8, kRgba8 };
struct { VkDevice device{}; bool hdr=false; bool offscreen=false; } dev;
bool coding_hdr=false;   // (vk_paint.cpp coding_hdr: record_target sets it for each recording)
// (with no window, what the overlays let go waits for the timeline too: vk_replay.cpp's two, as a test sets them)
uint64_t retirement=0, timeline_done=0;
uint64_t vk_retirement_value() { return retirement; }
uint64_t vk_timeline_completed() { return timeline_done; }
// (vk_paint.cpp's HDR10 coding of a colour, as a stand-in that changes every byte but alpha, by the paper white too)
Col hdr10_of(Col c, float white) { return c ^ (0x00FFFFFFu & ((Col)white * 0x010101u)); }
bool srgb_target=false, coherent=false;
// (record_target's paper white, taken once for a recording: vk_paint.cpp recording_white)
int recording_white=200;
int64_t presents=0;
constexpr int kPresentSlotsMax = 8;   // (vk_internal.h's: ui_texture_upload_wiring checks it)
#include "cut/uit_ring.inc"
#include "cut/uit_texture.inc"
;
#include "cut/uit_state.inc"
struct Buffer { std::vector<uint8_t> cpu, visible; bool coherent; };
struct Image { unsigned w,h,bpp; std::vector<uint8_t> bytes; VmaAllocation allocation; };
struct Copy { VkBuffer buffer; VkImage image; std::vector<VkBufferImageCopy> regions; };
std::map<VkBuffer, Buffer> buffers;
std::map<VkImage, Image> images;
std::map<VkImageView, VkImage> views;
std::map<VkDescriptorSet, VkImageView> sets;
std::vector<Copy> pending;
uintptr_t serial=10;
unsigned flushes=0, barriers=0;
uint64_t flushed_bytes=0;
std::string fault;
template<class T> T handle() { return reinterpret_cast<T>(++serial); }
bool create_buffer(uint64_t size, VkBufferUsageFlags usage, bool host_visible, VkBuffer& buffer, VmaAllocation& allocation, void** mapped) {
    require(size && usage==VK_BUFFER_USAGE_TRANSFER_SRC_BIT && host_visible,"mapped transfer staging request");
    if(fault=="buffer") return false;
    buffer=handle<VkBuffer>(); auto& b=buffers[buffer]; b.cpu.assign((size_t)size,0x99); b.visible.assign((size_t)size,0xcc); b.coherent=coherent;
    allocation=&b; *mapped=b.cpu.data(); return true;
}
void flush_mapped(VmaAllocation allocation,uint64_t size) {
    auto found=std::find_if(buffers.begin(),buffers.end(),[&](auto& item){return &item.second==allocation;});
    require(found!=buffers.end(),"flush must name the staging allocation");
    auto& b=found->second; require(size && size<=b.cpu.size(),"flush range must be within the staging allocation");
    std::copy_n(b.cpu.begin(),(size_t)size,b.visible.begin()); flushes++; flushed_bytes=size;
}
bool create_image(const VkImageCreateInfo& ci,VkImage& image,VmaAllocation& allocation) {
    if(fault=="image") return false;
    const unsigned bpp=ci.format==VK_FORMAT_R8_UNORM?1:4;
    image=handle<VkImage>(); allocation=reinterpret_cast<void*>(++serial);
    images[image]={ci.extent.width,ci.extent.height,bpp,std::vector<uint8_t>((size_t)ci.extent.width*ci.extent.height*bpp,0x77),allocation};
    return true;
}
VKAPI_ATTR VkResult VKAPI_CALL vkCreateImageView(VkDevice,const VkImageViewCreateInfo* ci,const VkAllocationCallbacks*,VkImageView* view) {
    if(fault=="view") return VK_ERROR_OUT_OF_DEVICE_MEMORY;
    require(images.count(ci->image),"view must refer to a live image");
    if(images.at(ci->image).bpp==1) require(ci->components.a==VK_COMPONENT_SWIZZLE_R && ci->components.r==VK_COMPONENT_SWIZZLE_ONE,"coverage seen as white, its alpha the R channel");
    *view=handle<VkImageView>(); views[*view]=ci->image; return VK_SUCCESS;
}
VKAPI_ATTR VkResult VKAPI_CALL vkAllocateDescriptorSets(VkDevice,const VkDescriptorSetAllocateInfo* ai,VkDescriptorSet* out) {
    require(ai->descriptorSetCount==1,"one set a texture");
    if(fault=="descriptor") return VK_ERROR_OUT_OF_POOL_MEMORY;
    *out=handle<VkDescriptorSet>(); sets[*out]=VK_NULL_HANDLE; return VK_SUCCESS;
}
VKAPI_ATTR void VKAPI_CALL vkUpdateDescriptorSets(VkDevice,uint32_t n,const VkWriteDescriptorSet* w,uint32_t,const VkCopyDescriptorSet*) {
    require(n==1 && sets.count(w->dstSet) && views.count(w->pImageInfo->imageView) &&
            w->pImageInfo->imageLayout==VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,"descriptor names the texture's view");
    sets[w->dstSet]=w->pImageInfo->imageView;
}
VKAPI_ATTR VkResult VKAPI_CALL vkFreeDescriptorSets(VkDevice,VkDescriptorPool,uint32_t n,const VkDescriptorSet* s) {
    for(uint32_t i=0;i<n;i++) require(sets.erase(s[i])==1,"set lifetime");
    return VK_SUCCESS;
}
VKAPI_ATTR void VKAPI_CALL vkDestroyImageView(VkDevice,VkImageView view,const VkAllocationCallbacks*) {
    for(auto& s:sets) require(s.second!=view,"set must be freed before its view");
    require(views.erase(view)==1,"view lifetime");
}
void destroy_image(VkImage image,VmaAllocation allocation) {
    require(images.count(image) && images.at(image).allocation==allocation,"image allocation ownership");
    for(auto& v:views) require(v.second!=image,"view must be destroyed before image");
    images.erase(image);
}
void destroy_buffer(VkBuffer buffer,VmaAllocation allocation) {
    require(buffers.count(buffer) && &buffers.at(buffer)==allocation,"staging allocation ownership"); buffers.erase(buffer);
}
void layout(VkCommandBuffer,VkImage image,VkImageLayout,VkImageLayout,VkPipelineStageFlags2,VkAccessFlags2,VkPipelineStageFlags2,VkAccessFlags2) {
    require(images.count(image),"barrier image must be live"); barriers++;
}
VKAPI_ATTR void VKAPI_CALL vkCmdCopyBufferToImage(VkCommandBuffer,VkBuffer buffer,VkImage image,VkImageLayout layout,uint32_t count,const VkBufferImageCopy* copies) {
    require(buffers.count(buffer) && images.count(image) && count && layout==VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,"valid copy resources");
    pending.push_back({buffer,image,std::vector<VkBufferImageCopy>(copies,copies+count)});
}
void submit() {
    // GPU execution happens after recording returns, not at vkCmdCopyBufferToImage.
    // A flush after recording but before submission is also valid Vulkan usage.
    for(auto& c:pending) {
        require(buffers.count(c.buffer) && images.count(c.image),"submitted resources must remain live");
        auto& b=buffers.at(c.buffer); auto& im=images.at(c.image); auto& bytes=b.coherent?b.cpu:b.visible;
        for(auto& r:c.regions) {
            require(r.bufferOffset%4==0 && r.imageOffset.x>=0 && r.imageOffset.y>=0,"copy offset/alignment");
            require(r.imageOffset.x+r.imageExtent.width<=im.w && r.imageOffset.y+r.imageExtent.height<=im.h,"copy rectangle bounds");
            for(unsigned y=0;y<r.imageExtent.height;y++) {
                const size_t src=(size_t)r.bufferOffset+(size_t)y*r.imageExtent.width*im.bpp;
                const size_t dst=((size_t)(r.imageOffset.y+y)*im.w+r.imageOffset.x)*im.bpp;
                require(src+r.imageExtent.width*im.bpp<=bytes.size(),"staging copy bounds");
                std::copy_n(bytes.begin()+src,r.imageExtent.width*im.bpp,im.bytes.begin()+dst);
            }
        }
    }
    pending.clear();
}
static void logf(const char*, ...) {}   // (give_set's line, once: no log here)
#include "cut/uit_uploader.inc"
static std::vector<uint8_t> pattern(unsigned w,unsigned h,bool alpha,unsigned seed) {
    std::vector<uint8_t> px((size_t)w*h*(alpha?1:4));
    for(unsigned y=0;y<h;y++) for(unsigned x=0;x<w;x++) {
        const size_t i=(size_t)y*w+x;
        if(alpha) { px[i]=uint8_t(x*23+y*31+seed*53); continue; }
        px[i*4]=uint8_t(x*17+y*3+seed*13); px[i*4+1]=uint8_t(x*5+y*19+seed*29);
        px[i*4+2]=uint8_t(x*11+y*7+seed*41); px[i*4+3]=uint8_t(x*23+y*31+seed*53);
    }
    return px;
}
static void init_pixels(Texture& tex,bool alpha,bool kept,unsigned seed) {
    tex.w=8; tex.h=6; tex.format=alpha?Format::kAlpha8:Format::kRgba8; tex.kept=kept; tex.pixels=pattern(8,6,alpha,seed);
}
/// tex as up on the GPU already, its image holding pattern seed 1
static void install_existing(Texture& tex,bool alpha) {
    tex.image=handle<VkImage>(); tex.alloc=reinterpret_cast<void*>(++serial); tex.view=handle<VkImageView>(); tex.set=handle<VkDescriptorSet>();
    images[tex.image]={8,6,alpha?1u:4u,pattern(8,6,alpha,1),tex.alloc}; views[tex.view]=tex.image; sets[tex.set]=tex.view; tex.up=true;
}
/// tex given back as user_texture_release gives it (vk_paint.cpp): its image, view and set to the dead list
static void release(Texture& tex) {
    Dead d{presents}; d.image=tex.image, d.alloc=tex.alloc, d.view=tex.view, d.set=tex.set; dead.push_back(d);
    tex.image=VK_NULL_HANDLE; tex.view=VK_NULL_HANDLE; tex.set=VK_NULL_HANDLE;
    if(tex.spare.image) {   // (and its spare, the other coding's image)
        Dead s{presents}; s.image=tex.spare.image, s.alloc=tex.spare.alloc, s.view=tex.spare.view, s.set=tex.spare.set; dead.push_back(s);
        tex.spare=Texture::Spare{};
    }
}
// In a window the overlays are recorded into each present's copy (vk_replay.cpp present_image), and the CPU knows a copy is
// done on the GPU only from present_image's wait for its frame slot: at present M, the copy of present M - S, S the ring's
// slots (present_slots_for: 3, and while frame generation's sets are on the game's timeline a slot per frame of two sets, up
// to kPresentSlotsMax). Presented ahead, a set's copies go to the GPU together, behind the game's next frame, so the GPU may
// be that far behind. What the copy of present used_at used (gone(): let go) must live through every ring's presents in
// flight, and still be let go after them
template<class Gone> static void ring_retire(int64_t used_at, Gone gone, const char* what) {
    int most=0, most_fg=0; bool most_two=false;
    for(int fg=0; fg<=8; fg++) for(bool two:{false,true}) {
        const int s=present_slots_for(fg,two);
        if(s>most) most=s, most_fg=fg, most_two=two;
    }
    for(int64_t m=used_at+1; m<=used_at+2*kPresentSlotsMax+2; m++) {
        presents=m; reap(false);
        if(gone() && m-used_at<most) {
            std::fprintf(stderr,"FAIL: %s, let go %lld presents after the copy that used it, while present_image keeps %d copies "
                         "in flight (frame generation %dx%s, present_slots_for): the GPU could still read it\n",what,
                         (long long)(m-used_at),most,most_fg,most_two?", two sets on the game's timeline":"");
            std::exit(1);
        }
    }
    require(gone(),"what the overlays let go is let go once the presents in flight are done");
}
static void finish(Texture& tex) {
    release(tex); reap(true);
    require(buffers.empty() && images.empty() && views.empty() && sets.empty() && dead.empty(),"retirement must release all resources");
}
static int run(const std::string& mode, bool is_coherent) {
    coherent=is_coherent;
    if(mode=="headless") dev.offscreen=true, retirement=7;   // (no window: RX_VK_SHOT_MENU's overlays, recorded on the timeline)
    const bool alpha=mode.rfind("alpha",0)==0;
    const bool dirty=mode.find("dirty")!=std::string::npos;
    Texture tex; init_pixels(tex,alpha,dirty,2);
    if(mode=="idle") {   // (up, nothing changed: no upload)
        install_existing(tex,alpha); require(upload({},tex) && buffers.empty() && pending.empty() && !flushes,"an unchanged texture has no upload");
        finish(tex); return 0;
    }
    if(mode=="destroy") { install_existing(tex,alpha); finish(tex); require(!flushes && pending.empty(),"destroy has no staging upload"); return 0; }
    if(mode=="ring-destroy") {   // (a texture given back: last sampled by the copy of present 5)
        install_existing(tex,alpha); presents=5; release(tex);
        ring_retire(5,[]{ return images.empty() && views.empty() && sets.empty(); },"a texture given back");
        require(buffers.empty() && dead.empty(),"ring-destroy: all released");
        return 0;
    }
    if(mode=="rgba-hdr-flip") {   // (a pop-out open under HDR10: each present codes the images for SDR, then HDR10 again)
        coding_hdr=false;
        require(upload({},tex),"SDR made"); submit();
        coding_hdr=true;
        require(upload({},tex) && pending.size()==1,"HDR10 made"); submit();
        const size_t sets_two=sets.size(), images_two=images.size();
        require(sets_two==2 && images_two==2,"both codings are kept, one set each");
        const VkImage hdr_image=tex.image;
        for(int present=1; present<=20; present++) {
            presents=present;
            coding_hdr=false; require(upload({},tex) && pending.empty(),"SDR swapped in, nothing made or copied");
            require(images.at(tex.image).bytes==pattern(8,6,false,2),"the SDR image holds the sRGB bytes");
            coding_hdr=true; require(upload({},tex) && pending.empty() && tex.image==hdr_image,"HDR10 swapped back, nothing made");
            reap(false);
            require(sets.size()==sets_two && images.size()==images_two,"repeated flips spend no descriptor set and make no image");
            for(const Dead& d:dead) require(!d.image && !d.set,"a flip lets no image or set go");
        }
        recording_white=300;   // (another paper white: both old images are let go, only after the presents in flight)
        presents=30;
        require(upload({},tex) && pending.size()==1,"another white: made again"); submit();
        const VkImage old_hdr=hdr_image; const VkImageView old_view=tex.view;
        require(!dead.empty(),"the replaced images wait in the dead list");
        ring_retire(30,[&]{ return !images.count(old_hdr); },"an HDR10 image replaced by another paper white");
        require(images.size()==1 && sets.size()==1 && images.count(tex.image),"only the image in use is left");
        (void)old_view;
        finish(tex); std::puts("PASS: the SDR and HDR10 images swap without new sets"); return 0;
    }
    if(mode=="rgba-hdr-switch") {   // (a colour image made for an SDR window, then the HDR row turned on in play: create_swapchain
                                    // sets coding_hdr; the image must be coded again, whole, as HDR10 shows it)
        require(upload({},tex) && pending.size()==1,"upload for the SDR window");
        const VkImage first=tex.image; submit();
        require(images.at(first).bytes==pattern(8,6,false,2),"SDR: the sRGB bytes as they are");
        coding_hdr=true; presents=3;
        require(upload({},tex),"upload after the window became HDR10");
        if(tex.image==first || pending.size()!=1 || pending[0].image!=tex.image) {
            std::fprintf(stderr,"FAIL: the window became HDR10 and the colour image was not made again: still its sRGB bytes, "
                         "read as PQ codes (a white at 10,000 nits)\n");
            std::exit(1);
        }
        submit();
        const auto hdr_bytes=[&](int white) {
            auto b=pattern(8,6,false,2);
            for(size_t i=0;i<b.size();i+=4) { Col c; std::memcpy(&c,&b[i],4); c=hdr10_of(c,(float)white); std::memcpy(&b[i],&c,4); }
            return b;
        };
        require(images.at(tex.image).bytes==hdr_bytes(recording_white),"HDR10: the image's bytes coded as HDR10 shows them");
        require(upload({},tex) && pending.empty(),"coded for this window already: nothing made again");
        recording_white=300;   // (the paper white changed in play, the HDR row still on: coded again at the new white)
        require(upload({},tex) && pending.size()==1,"the paper white changed: the image made again");
        submit();
        require(images.at(tex.image).bytes==hdr_bytes(300),"HDR10 at the new paper white: the image's bytes coded with it");
        coding_hdr=false;   // (back to SDR: the original sRGB bytes, from the pixels kept)
        require(upload({},tex) && pending.size()==1,"the HDR row turned off: the image made again");
        submit();
        require(images.at(tex.image).bytes==pattern(8,6,false,2),"SDR again: the original bytes are back");
        // (every image the switches replaced is let go only after the presents in flight, with its view and set)
        require(!dead.empty() && images.size()>1,"the replaced images wait in the dead list while presents may still read them");
        // (each replaced image lives through the presents in flight counted from the present that replaced it)
        const VkImage replaced_first=first;
        ring_retire(3,[&]{ return !images.count(replaced_first); },"the image an HDR switch replaced");
        // (what is left: the image in use and the spare, the HDR10 image at the paper white now, kept for the next flip)
        presents=100; reap(false);   // (long past every present in flight)
        require(images.size()==2 && views.size()==2 && sets.size()==2 && buffers.empty(),"every other replaced image is let go in the end");
        require(images.count(tex.spare.image) && tex.spare.coded!=tex.coded,"the spare is the other coding's image");
        require(images.count(tex.image) && views.count(tex.view) && sets.count(tex.set),"the image in use is never let go");
        finish(tex); std::puts("PASS: a colour image coded again when the window's HDR changes");
        return 0;
    }
    auto expected=pattern(8,6,alpha,2);
    if(dirty) {   // (a kept texture, up, two rects of it changed: those alone uploaded)
        install_existing(tex,alpha); expected=pattern(8,6,alpha,1);
        const std::vector<Texture::Rect> rects{{0,1,2,2},{5,4,3,2}};
        tex.updates=rects;
        const unsigned bpp=alpha?1:4;
        for(auto& r:rects) for(int y=r.y;y<r.y+r.h;y++) for(int x=r.x;x<r.x+r.w;x++)
            for(unsigned ch=0;ch<bpp;ch++) expected[((size_t)y*8+x)*bpp+ch]=tex.pixels[((size_t)y*8+x)*bpp+ch];
    }
    if(mode=="failure-descriptor") {   // (no set to be had, the pool spent: the image is uploaded, its draws wait for one)
        fault="descriptor"; srgb_target=alpha;
        require(upload({},tex),"a texture with no descriptor set is still uploaded");
        require(tex.up && tex.image && tex.view && !tex.set && pending.size()==1,"no set: uploaded, only its draws wait");
        fault.clear();
        require(upload({},tex) && tex.set && pending.size()==1,"its set made at the next upload, nothing copied again");
        VkImage image=pending[0].image; submit();
        require(images.at(image).bytes==expected,"GPU must see the texture's bytes");
        finish(tex);
        return 0;
    }
    if(mode.rfind("failure-",0)==0) {
        fault=mode.substr(8);
        require(!upload({},tex),"a failed create says so");
        require(!tex.up && !tex.image && !tex.view && !tex.set && !tex.pixels.empty(),"failed create must remain retryable");
        require(buffers.empty() && images.empty() && views.empty() && sets.empty() && dead.empty() && pending.empty() && !flushes,
                "failed create must not flush or record");
        fault.clear();
    }
    srgb_target=alpha;
    require(upload({},tex),"upload");
    require(tex.up && tex.set && pending.size()==1 && barriers==2,"successful upload publication/recording");
    require(dirty ? tex.updates.empty() && !tex.pixels.empty() : tex.pixels.empty()==alpha,
            "a kept texture keeps its pixels, and so does a colour one (coded again for another window); a coverage one lets them go");
    require(flushes<=1,"one staging range is sufficient");
    auto& staged=buffers.at(pending[0].buffer); if(flushes) require(flushed_bytes<=staged.cpu.size() && flushed_bytes>0,"flush must cover the packed staging range");
    VkImage image=pending[0].image; submit();
    require(images.at(image).bytes==expected,"GPU must see expected RGBA/alpha bytes and preserve untouched pixels");
    if(dev.offscreen) {
        presents=kFramesLater; timeline_done=6;   // (the presents counted too, and the timeline)
        reap(false); require(!buffers.empty(),"headless: staging must live until the timeline is past its last use");
        timeline_done=7; reap(false); require(buffers.empty(),"headless: staging retires once the timeline is past it");
    } else {
        ring_retire(0,[]{ return buffers.empty(); },"an upload's staging buffer");
    }
    finish(tex);
    return 0;
}

static int run_case(const char* name) {
  const std::string s = name;
  const size_t sp = s.find(' ');
  return run(s.substr(0, sp), s.substr(sp + 1) == "coherent");
}
TEST_CASE("UI texture uploads and their retirement") {
  for (const char* cache : {"coherent", "noncoherent"})
    for (const char* c : {"rgba-create", "alpha-create", "rgba-dirty", "alpha-dirty", "failure-buffer", "failure-image", "failure-view",
                          "failure-descriptor", "destroy", "ring-destroy", "idle", "headless", "rgba-hdr-switch", "rgba-hdr-flip"}) {
      const SelfRun r = run_self(std::string(c) + " " + cache);
      CHECK_MESSAGE(r.status == 0, c, " ", cache, ": ", r.out);
    }
  CHECK(src_has(read_repo_file("gpu/vk/vk_internal.h"), "constexpr int kPresentSlotsMax = 8;"));
}
LS_SELF_MAIN(run_case)
