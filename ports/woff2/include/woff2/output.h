#ifndef _MIND_PORTS_WOFF2_OUTPUT_H
#define _MIND_PORTS_WOFF2_OUTPUT_H

#include <stddef.h>
#include <stdint.h>
#include <string.h>

#ifdef __cplusplus
#include <string>

namespace woff2 {

class WOFF2Out {
public:
    virtual ~WOFF2Out() = default;
    virtual bool Write(const void *buf, size_t n) = 0;
    virtual bool Write(const void *buf, size_t offset, size_t n) = 0;
    virtual size_t Size() = 0;
};

class WOFF2StringOut : public WOFF2Out {
public:
    explicit WOFF2StringOut(std::string *dst)
        : dst_(dst), max_size_(128u * 1024u * 1024u) {}

    bool Write(const void *buf, size_t n) override {
        return Write(buf, dst_->size(), n);
    }

    bool Write(const void *buf, size_t offset, size_t n) override {
        if (!dst_ || offset > max_size_ || n > max_size_ - offset) {
            return false;
        }
        if (offset + n > dst_->size()) {
            dst_->resize(offset + n);
        }
        if (n > 0) {
            memcpy(&(*dst_)[0] + offset, buf, n);
        }
        return true;
    }

    size_t Size() override {
        return dst_ ? dst_->size() : 0;
    }

    size_t max_size() const { return max_size_; }
    void SetMaxSize(size_t max_size) {
        max_size_ = max_size;
        if (dst_ && dst_->size() > max_size_) {
            dst_->resize(max_size_);
        }
    }

private:
    std::string *dst_;
    size_t max_size_;
};

class WOFF2MemoryOut : public WOFF2Out {
public:
    WOFF2MemoryOut(uint8_t *buf, size_t buf_size)
        : buf_(buf), buf_size_(buf_size), offset_(0) {}

    bool Write(const void *buf, size_t n) override {
        return Write(buf, offset_, n);
    }

    bool Write(const void *buf, size_t offset, size_t n) override {
        if (!buf_ || offset > buf_size_ || n > buf_size_ - offset) {
            return false;
        }
        if (n > 0) {
            memcpy(buf_ + offset, buf, n);
        }
        if (offset + n > offset_) {
            offset_ = offset + n;
        }
        return true;
    }

    size_t Size() override { return offset_; }

private:
    uint8_t *buf_;
    size_t buf_size_;
    size_t offset_;
};

} // namespace woff2
#endif /* __cplusplus */

#endif /* _MIND_PORTS_WOFF2_OUTPUT_H */
