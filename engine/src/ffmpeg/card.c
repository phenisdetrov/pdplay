// The graphics card that draws the window as a device of ffmpeg, and copies of the frames that are decoded on it.
#include "inside.h"

#include <libavutil/hwcontext.h>
#include <libavutil/hwcontext_vulkan.h>
#include <libavutil/mem.h>
#include <libavutil/pixdesc.h>
#include <string.h>

#define LONGEST_COPY 2000000000ull // nanoseconds

#define FUNCTIONS(X) \
    X(AllocateCommandBuffers) X(AllocateMemory) X(BeginCommandBuffer) X(BindImageMemory) X(CmdCopyImage) \
    X(CmdPipelineBarrier2) X(CreateCommandPool) X(CreateImage) X(CreateSemaphore) X(DestroyCommandPool) \
    X(DestroyImage) X(DestroySemaphore) X(EndCommandBuffer) X(FreeMemory) X(GetDeviceQueue) \
    X(GetImageMemoryRequirements) X(QueueSubmit2) X(ResetCommandPool) X(WaitSemaphores)

struct PdCard {
    AVBufferRef *context;
    const char **extensions; // ffmpeg looks at them again for each decoder
    void (*lock)(void);
    void (*unlock)(void);
    VkDevice device;
    VkPhysicalDeviceMemoryProperties memory;
    struct {
#define FIELD(name) PFN_vk##name name;
        FUNCTIONS(FIELD)
#undef FIELD
    } vk;
    VkQueue queue; // the one that copies
    // The families whose queues touch a copy: the first one, which draws the window, and that of `queue`.
    uint32_t families[2];
};

// ---- the device

// ffmpeg calls these around each submission. The lock is one for all queues: they all have to rest when the window
// changes its size.
static void lock_queue(AVHWDeviceContext *context, uint32_t family, uint32_t index) {
    (void)family, (void)index;
    ((const PdCard *)context->user_opaque)->lock();
}

static void unlock_queue(AVHWDeviceContext *context, uint32_t family, uint32_t index) {
    (void)family, (void)index;
    ((const PdCard *)context->user_opaque)->unlock();
}

static int load(PdCard *card, const PdDevice *device) {
    PFN_vkGetInstanceProcAddr get = (PFN_vkGetInstanceProcAddr)device->get_instance_proc_addr;
    VkInstance instance = (VkInstance)device->instance;
    PFN_vkGetDeviceProcAddr get_of_device = (PFN_vkGetDeviceProcAddr)get(instance, "vkGetDeviceProcAddr");
    PFN_vkGetPhysicalDeviceMemoryProperties get_memory =
        (PFN_vkGetPhysicalDeviceMemoryProperties)get(instance, "vkGetPhysicalDeviceMemoryProperties");
    if (!get_of_device || !get_memory)
        return 0;
    get_memory((VkPhysicalDevice)device->physical_device, &card->memory);
#define LOAD(name) \
    if (!(card->vk.name = (PFN_vk##name)get_of_device(card->device, "vk" #name))) \
        return 0;
    FUNCTIONS(LOAD)
#undef LOAD
    return 1;
}

static int describe_device(PdCard *card, const PdDevice *device) {
    AVHWDeviceContext *context = (AVHWDeviceContext *)card->context->data;
    context->user_opaque = card;
    AVVulkanDeviceContext *vulkan = context->hwctx;
    vulkan->get_proc_addr = (PFN_vkGetInstanceProcAddr)device->get_instance_proc_addr;
    vulkan->inst = (VkInstance)device->instance;
    vulkan->phys_dev = (VkPhysicalDevice)device->physical_device;
    vulkan->act_dev = card->device;
    vulkan->device_features.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2;
    card->extensions = av_memdup(device->extensions, device->extension_count * sizeof(*device->extensions));
    vulkan->enabled_dev_extensions = card->extensions;
    vulkan->nb_enabled_dev_extensions = device->extension_count;
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wdeprecated-declarations"
    vulkan->lock_queue = lock_queue;
    vulkan->unlock_queue = unlock_queue;
#pragma GCC diagnostic pop
    for (int i = 0; i < device->family_count; i++) {
        PdQueueFamily family = device->families[i];
        vulkan->qf[vulkan->nb_qf++] = (AVVulkanDeviceQueueFamily){family.index, family.count, family.flags, 0};
    }
    return av_hwdevice_ctx_init(card->context) >= 0;
}

PdCard *pd_card_open(const PdDevice *device) {
    PdCard *card = av_mallocz(sizeof(*card));
    card->device = (VkDevice)device->device;
    card->lock = device->lock;
    card->unlock = device->unlock;
    card->context = av_hwdevice_ctx_alloc(AV_HWDEVICE_TYPE_VULKAN);
    int is_usable = card->context && device->family_count > 0 && load(card, device);
    if (is_usable) {
        card->families[1] = device->families[device->family_count - 1].index;
        card->vk.GetDeviceQueue(card->device, card->families[1], 0, &card->queue);
        is_usable = card->queue && describe_device(card, device);
    }
    if (!is_usable) {
        pd_card_close(card);
        return NULL;
    }
    return card;
}

void pd_card_close(PdCard *card) {
    av_buffer_unref(&card->context);
    av_free(card->extensions);
    av_free(card);
}

AVBufferRef *pd_card_context(const PdCard *card) { return card->context; }

// ---- frames on the card

static enum AVPixelFormat format_of(const AVFrame *frame) {
    return ((const AVHWFramesContext *)frame->hw_frames_ctx->data)->sw_format;
}

int pd_frame_is_damaged(const AVFrame *frame) {
    return frame->decode_error_flags || frame->flags & AV_FRAME_FLAG_CORRUPT;
}

int pd_card_describe(const PdDecoder *decoder, const AVFrame *frame, PdPicture *out) {
    if (frame->format != AV_PIX_FMT_VULKAN || !frame->hw_frames_ctx)
        return PD_ERROR;
    const AVPixFmtDescriptor *format = av_pix_fmt_desc_get(format_of(frame));
    const AVPixFmtDescriptor *coded = av_pix_fmt_desc_get(decoder->context->sw_pix_fmt);
    if (!format || !coded || av_pix_fmt_count_planes(format_of(frame)) != 2 ||
        format->nb_components != coded->nb_components || format->comp[0].depth != coded->comp[0].depth ||
        format->log2_chroma_w != coded->log2_chroma_w || format->log2_chroma_h != coded->log2_chroma_h ||
        format->flags & AV_PIX_FMT_FLAG_BE)
        return PD_ERROR;
    // In memory ffmpeg cuts the left edge only as far as the alignment allows. The picture must not depend on the card.
    if (frame->crop_left)
        return PD_ERROR;
    // The same frame as it would be in memory.
    AVFrame *in_memory = av_frame_alloc();
    av_frame_copy_props(in_memory, frame);
    in_memory->format = format_of(frame);
    in_memory->width = frame->width;
    in_memory->height = frame->height - frame->crop_top;
    int code = pd_picture_describe(decoder, in_memory, NULL, out);
    // The older formats with the full range in their name are the only sign of it in some streams.
    out->full_range |= !strncmp(coded->name, "yuvj", 4);
    out->samples.is_plain = 1;
    av_frame_free(&in_memory);
    return code;
}

// ---- copies

struct PdCopy {
    const PdCard *card;
    PdImages images;
    VkImage image[2];
    VkDeviceMemory memory[2];
    VkCommandPool pool;
    VkCommandBuffer commands;
    VkSemaphore done;
    uint64_t value; // of `done` when the last copy is over
};

static PdImages images_for(const AVFrame *frame) {
    const AVPixFmtDescriptor *format = av_pix_fmt_desc_get(format_of(frame));
    int width = frame->width, height = frame->height - frame->crop_top;
    return (PdImages){
        .width = {width, AV_CEIL_RSHIFT(width, format->log2_chroma_w)},
        .height = {height, AV_CEIL_RSHIFT(height, format->log2_chroma_h)},
        .two_bytes = format->comp[0].depth + format->comp[0].shift > 8,
    };
}

static int memory_type(const PdCard *card, uint32_t allowed) {
    for (uint32_t i = 0; i < card->memory.memoryTypeCount; i++)
        if (allowed & 1u << i && card->memory.memoryTypes[i].propertyFlags & VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT)
            return i;
    return -1;
}

static int create_image(PdCopy *copy, int i) {
    const PdCard *card = copy->card;
    static const VkFormat formats[2][2] = {
        {VK_FORMAT_R8_UNORM, VK_FORMAT_R8G8_UNORM},
        {VK_FORMAT_R8G8_UNORM, VK_FORMAT_R8G8B8A8_UNORM},
    };
    int is_shared = card->families[0] != card->families[1];
    VkImageCreateInfo image = {
        .sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
        .imageType = VK_IMAGE_TYPE_2D,
        .format = formats[copy->images.two_bytes][i],
        .extent = {copy->images.width[i], copy->images.height[i], 1},
        .mipLevels = 1,
        .arrayLayers = 1,
        .samples = VK_SAMPLE_COUNT_1_BIT,
        .usage = VK_IMAGE_USAGE_TRANSFER_DST_BIT | VK_IMAGE_USAGE_SAMPLED_BIT,
        .sharingMode = is_shared ? VK_SHARING_MODE_CONCURRENT : VK_SHARING_MODE_EXCLUSIVE,
        .queueFamilyIndexCount = is_shared ? 2 : 0,
        .pQueueFamilyIndices = card->families,
    };
    if (card->vk.CreateImage(card->device, &image, NULL, &copy->image[i]) != VK_SUCCESS)
        return 0;
    copy->images.image[i] = (uint64_t)copy->image[i];
    VkMemoryRequirements needs;
    card->vk.GetImageMemoryRequirements(card->device, copy->image[i], &needs);
    int type = memory_type(card, needs.memoryTypeBits);
    VkMemoryAllocateInfo memory = {
        .sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
        .allocationSize = needs.size,
        .memoryTypeIndex = type,
    };
    return type >= 0 && card->vk.AllocateMemory(card->device, &memory, NULL, &copy->memory[i]) == VK_SUCCESS &&
           card->vk.BindImageMemory(card->device, copy->image[i], copy->memory[i], 0) == VK_SUCCESS;
}

static int create_commands(PdCopy *copy) {
    const PdCard *card = copy->card;
    VkCommandPoolCreateInfo pool = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
        .queueFamilyIndex = card->families[1],
    };
    if (card->vk.CreateCommandPool(card->device, &pool, NULL, &copy->pool) != VK_SUCCESS)
        return 0;
    VkCommandBufferAllocateInfo commands = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
        .commandPool = copy->pool,
        .level = VK_COMMAND_BUFFER_LEVEL_PRIMARY,
        .commandBufferCount = 1,
    };
    return card->vk.AllocateCommandBuffers(card->device, &commands, &copy->commands) == VK_SUCCESS;
}

static int create_semaphore(PdCopy *copy) {
    VkSemaphoreTypeCreateInfo timeline = {
        .sType = VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO,
        .semaphoreType = VK_SEMAPHORE_TYPE_TIMELINE,
    };
    VkSemaphoreCreateInfo semaphore = {.sType = VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, .pNext = &timeline};
    return copy->card->vk.CreateSemaphore(copy->card->device, &semaphore, NULL, &copy->done) == VK_SUCCESS;
}

PdCopy *pd_copy_create(const PdCard *card, const AVFrame *frame) {
    PdCopy *copy = av_mallocz(sizeof(*copy));
    copy->card = card;
    copy->images = images_for(frame);
    if (!create_image(copy, 0) || !create_image(copy, 1) || !create_commands(copy) || !create_semaphore(copy)) {
        pd_copy_free(copy);
        return NULL;
    }
    return copy;
}

void pd_copy_free(PdCopy *copy) {
    const PdCard *card = copy->card;
    if (copy->done)
        pd_copy_is_done(copy, 1);
    card->vk.DestroySemaphore(card->device, copy->done, NULL);
    card->vk.DestroyCommandPool(card->device, copy->pool, NULL);
    for (int i = 0; i < 2; i++) {
        card->vk.DestroyImage(card->device, copy->image[i], NULL);
        card->vk.FreeMemory(card->device, copy->memory[i], NULL);
    }
    av_free(copy);
}

int pd_copy_fits(const PdCopy *copy, const AVFrame *frame) {
    PdImages needed = images_for(frame);
    memcpy(needed.image, copy->images.image, sizeof(needed.image));
    return !memcmp(&needed, &copy->images, sizeof(needed));
}

int pd_copy_is_done(const PdCopy *copy, int patient) {
    const PdCard *card = copy->card;
    VkSemaphoreWaitInfo wait = {
        .sType = VK_STRUCTURE_TYPE_SEMAPHORE_WAIT_INFO,
        .semaphoreCount = 1,
        .pSemaphores = &copy->done,
        .pValues = &copy->value,
    };
    return card->vk.WaitSemaphores(card->device, &wait, patient ? LONGEST_COPY : 0) == VK_SUCCESS;
}

void pd_copy_images(const PdCopy *copy, PdImages *out) { *out = copy->images; }

static VkImageMemoryBarrier2 barrier(VkImage image, VkImageLayout from, VkImageLayout to, VkAccessFlags2 before,
                                     VkAccessFlags2 after) {
    return (VkImageMemoryBarrier2){
        .sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2,
        .srcStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT,
        .srcAccessMask = before,
        .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT,
        .dstAccessMask = after,
        .oldLayout = from,
        .newLayout = to,
        .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
        .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
        .image = image,
        .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1},
    };
}

static int record(PdCopy *copy, const AVFrame *frame, const AVVkFrame *from) {
    const PdCard *card = copy->card;
    const AVPixFmtDescriptor *format = av_pix_fmt_desc_get(format_of(frame));
    VkCommandBufferBeginInfo begin = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
        .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
    };
    if (card->vk.ResetCommandPool(card->device, copy->pool, 0) != VK_SUCCESS ||
        card->vk.BeginCommandBuffer(copy->commands, &begin) != VK_SUCCESS)
        return 0;
    const VkImageLayout source = VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, target = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
    const VkAccessFlags2 write = VK_ACCESS_2_TRANSFER_WRITE_BIT;
    VkImageMemoryBarrier2 barriers[] = {
        barrier(from->img[0], from->layout[0], source, VK_ACCESS_2_MEMORY_WRITE_BIT, VK_ACCESS_2_TRANSFER_READ_BIT),
        barrier(copy->image[0], VK_IMAGE_LAYOUT_UNDEFINED, target, 0, write),
        barrier(copy->image[1], VK_IMAGE_LAYOUT_UNDEFINED, target, 0, write),
    };
    VkDependencyInfo dependency = {
        .sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO,
        .imageMemoryBarrierCount = FF_ARRAY_ELEMS(barriers),
        .pImageMemoryBarriers = barriers,
    };
    card->vk.CmdPipelineBarrier2(copy->commands, &dependency);
    for (int i = 0; i < 2; i++) {
        VkImageCopy region = {
            .srcSubresource = {i ? VK_IMAGE_ASPECT_PLANE_1_BIT : VK_IMAGE_ASPECT_PLANE_0_BIT, 0, 0, 1},
            .srcOffset = {0, frame->crop_top >> (i ? format->log2_chroma_h : 0), 0},
            .dstSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1},
            .extent = {copy->images.width[i], copy->images.height[i], 1},
        };
        card->vk.CmdCopyImage(copy->commands, from->img[0], source, copy->image[i], target, 1, &region);
    }
    return card->vk.EndCommandBuffer(copy->commands) == VK_SUCCESS;
}

// ffmpeg's rule for a frame: wait for its semaphore, signal the next value, leave its new state in it.
static int submit(PdCopy *copy, AVVkFrame *from) {
    const PdCard *card = copy->card;
    VkCommandBufferSubmitInfo commands = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_SUBMIT_INFO,
        .commandBuffer = copy->commands,
    };
    VkSemaphoreSubmitInfo decoded = {
        .sType = VK_STRUCTURE_TYPE_SEMAPHORE_SUBMIT_INFO,
        .semaphore = from->sem[0],
        .value = from->sem_value[0],
        .stageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT,
    };
    VkSemaphoreSubmitInfo copied[2] = {decoded, decoded};
    copied[0].value++;
    copied[1].semaphore = copy->done;
    copied[1].value = copy->value + 1;
    VkSubmitInfo2 work = {
        .sType = VK_STRUCTURE_TYPE_SUBMIT_INFO_2,
        .waitSemaphoreInfoCount = 1,
        .pWaitSemaphoreInfos = &decoded,
        .commandBufferInfoCount = 1,
        .pCommandBufferInfos = &commands,
        .signalSemaphoreInfoCount = FF_ARRAY_ELEMS(copied),
        .pSignalSemaphoreInfos = copied,
    };
    card->lock();
    VkResult result = card->vk.QueueSubmit2(card->queue, 1, &work, VK_NULL_HANDLE);
    card->unlock();
    if (result != VK_SUCCESS)
        return 0;
    from->sem_value[0]++;
    from->layout[0] = VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL;
    from->access[0] = VK_ACCESS_2_TRANSFER_READ_BIT;
    copy->value++;
    return 1;
}

int pd_copy_start(PdCopy *copy, const AVFrame *frame) {
    AVHWFramesContext *frames = (AVHWFramesContext *)frame->hw_frames_ctx->data;
    AVVulkanFramesContext *vulkan = frames->hwctx;
    AVVkFrame *from = (AVVkFrame *)frame->data[0];
    vulkan->lock_frame(frames, from);
    // The planes have to be in one image.
    int is_sent = !from->img[1] && record(copy, frame, from) && submit(copy, from);
    vulkan->unlock_frame(frames, from);
    return is_sent ? PD_OK : PD_ERROR;
}
