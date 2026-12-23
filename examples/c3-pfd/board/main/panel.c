// LCKFB ESP32-C3, same pins and panel configuration as EmbedTS indicator.c.
#include <stdio.h>
#include <stdarg.h>
#include <string.h>
#include <stdint.h>
#include "esp_timer.h"
#include "esp_rom_crc.h"
#include "esp_heap_caps.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "driver/gpio.h"
#include "esp_attr.h"
#include "esp_lcd_panel_io.h"
#include "esp_lcd_panel_ops.h"
#include "esp_lcd_panel_st7789.h"
static esp_lcd_panel_io_handle_t io;
static esp_lcd_panel_handle_t panel;
static DMA_ATTR uint16_t pixels[2][240*16];
static unsigned staging, in_flight;
static bool dual, leased;
static bool busy;
static unsigned live,peak,calls,blocks,tx;
extern void pfd_start(void);
extern void pfd_poll_download(void);
uint32_t clock_us(void){return (uint32_t)esp_timer_get_time();}
void probe_fail(unsigned line){
    printf("PFD_FAIL line=%u live=%u\n",line,live);
    fflush(stdout);
    for(;;) vTaskDelay(1000);
}
void *probe_alloc(size_t size,size_t align){
    void *p=heap_caps_aligned_alloc(align<8?8:align,size,MALLOC_CAP_8BIT|MALLOC_CAP_INTERNAL);
    if(!p)probe_fail(0);
    live+=size;
    calls++;
    blocks++;
    if(live>peak)peak=live;
    return p;
}
void probe_free(void *p,size_t size){
    live-=size;
    blocks--;
    heap_caps_free(p);
}
// At most one transfer is in flight. A second slot overlaps only
// preparation of the next payload, never two panel transactions.
void drain_transfer(void);
void select_staging(bool alternate){
    if(busy || leased)probe_fail(10);
    dual=alternate;
    staging=0;
}
uint16_t *pfd_buffer(void){
    if(leased)probe_fail(11);
    if(!dual)drain_transfer();
    if(busy && staging==in_flight)probe_fail(4);
    leased=true;
    return pixels[staging];
}
static unsigned crc,crc_us,bus_us,record[48][4];
bool pfd_measuring=true;
static unsigned elapsed[16], invocations[16];
void account(unsigned slot, unsigned usec){
    if(pfd_measuring){
        if(slot>=16)probe_fail(7);
        elapsed[slot]+=usec;
        invocations[slot]++;
    }
}
void mark_frame(size_t i,unsigned plan){
    // Exclude the first (forced-full) frame from primitive summaries.
    if(i==0){
        memset(elapsed,0,sizeof(elapsed));
        memset(invocations,0,sizeof(invocations));
    }
    if(!pfd_measuring)return;
    if(i>=48)probe_fail(3);
    record[i][0]=crc;record[i][1]=crc_us;record[i][2]=bus_us;record[i][3]=plan;
    crc=crc_us=bus_us=0;
}
// No pending DMA access may outlive a frame or a staging buffer lease.
void drain_transfer(void){
    if(!busy)return;
    unsigned t=pfd_measuring?clock_us():0;
    ESP_ERROR_CHECK(esp_lcd_panel_io_tx_param(io,-1,NULL,0));
    busy=false;
    if(pfd_measuring)bus_us+=clock_us()-t;
}
void transmit(int x,int y,size_t w,size_t h){
    if(!leased || (busy && staging==in_flight))probe_fail(12);
    if(x<0||y<0||w==0||h==0||x+w>240||y+h>320||w*h>3840)probe_fail(1);
    unsigned t=pfd_measuring?clock_us():0;
    if(pfd_measuring){
        crc=esp_rom_crc32_le(crc,(const uint8_t *)pixels[staging],2*w*h);
        crc_us+=clock_us()-t;
    }
    drain_transfer();
    if(pfd_measuring)t=clock_us();
    ESP_ERROR_CHECK(esp_lcd_panel_draw_bitmap(panel,x,y,x+w,y+h,pixels[staging]));
    leased=false;
    in_flight=staging;
    if(dual)staging^=1;
    busy=true;
    if(pfd_measuring){bus_us+=clock_us()-t;tx++;}
}
void wait_frame(unsigned elapsed){
    pfd_poll_download();
    static bool visible;
    if(!visible){ESP_ERROR_CHECK(gpio_set_level(GPIO_NUM_2,0));visible=true;}
    vTaskDelay(elapsed<33333?(33333-elapsed+999)/1000:1);
}
typedef struct{unsigned build,render,io,px,flush,loop_us;} sample_t;
// UART data is independently verifiable. Send redundant batches only
// after measurement. Host accepts a complete CRC-valid copy or reports a gap.
static void line(const char *format, ...){
    char text[256];
    va_list args;
    va_start(args,format);
    int n=vsnprintf(text,sizeof(text),format,args);
    va_end(args);
    if(n<=0 || n>=(int)sizeof(text))probe_fail(4);
    uint32_t checksum=esp_rom_crc32_le(0,(const uint8_t *)text,n);
    printf("@%s*%08x\n",text,(unsigned)checksum);
}
// Replay the most recent full-width bottom strip at its original position.
// No conversion, CRC or drawing is included in this isolated bus control.
void measure_bus(void){
    if(busy)probe_fail(6);
    unsigned start=clock_us();
    for(unsigned i=0;i<20;i++){
        ESP_ERROR_CHECK(esp_lcd_panel_draw_bitmap(panel,0,304,240,320,pixels[0]));
        ESP_ERROR_CHECK(esp_lcd_panel_io_tx_param(io,-1,NULL,0));
    }
    unsigned duration=clock_us()-start;
    for(unsigned copy=0;copy<3;copy++)line("S 0 0 20 %u",duration);
}
void summarize(int engine,int k,const sample_t *s,size_t n,unsigned *heap,const unsigned *backend){
    multi_heap_info_t info;
    if(!heap_caps_check_integrity_all(true))probe_fail(2);
    heap_caps_get_info(&info,MALLOC_CAP_INTERNAL|MALLOC_CAP_8BIT);
    heap[0]=info.total_free_bytes;heap[1]=info.minimum_free_bytes;heap[2]=info.largest_free_block;
    unsigned stack=(unsigned)uxTaskGetStackHighWaterMark(NULL);
    for(unsigned copy=0;copy<3;copy++){
        line("D %d %d %u %u %u %u %u %u %u",engine,k,backend[0],backend[1],backend[2],
             backend[3],backend[4],backend[5],backend[6]);
        line("B %d %d %u %u %u %u %u %u %u %u %u",engine,k,heap[0],heap[1],heap[2],
            stack,live,peak,blocks,calls,tx);
        for(unsigned a=0;a<(engine>=3 ? 16 : 8);a++)
            line("P %d %d %u %u %u",engine,k,a,elapsed[a],invocations[a]);
        for(size_t i=0;i<n;i++){
            line("F %d %d %u %u %u %u %u %u %u %u %u %u %u",engine,k,(unsigned)i,
              s[i].build,s[i].render,s[i].io,s[i].px,s[i].flush,s[i].loop_us,record[i][0],record[i][1],record[i][2],record[i][3]);
            if(i%8==7)vTaskDelay(4);
        }
        fflush(stdout);
        vTaskDelay(17);
    }
    calls=tx=0;peak=live;
}
void scope_packet(const uint8_t *p,size_t len){
    for(int copy=0;copy<3;copy++){
        printf("SCOPE ");
        for(size_t i=0;i<len;i++)printf("%02x",p[i]);
        printf("\n");
        fflush(stdout);
        vTaskDelay(10);
    }
}
// The payload CRC, software timing hooks and phase stamps are off.
// Emit timing records only after all 48 steps and their drains.
void light_report(int round,int engine,int scene,const sample_t *s){
    if(pfd_measuring || busy || leased || !heap_caps_check_integrity_all(true))probe_fail(13);
    for(unsigned copy=0;copy<3;++copy){
        for(unsigned i=0;i<48;++i){
            line("L %d %d %u %u %u %u %u",round*7+engine,scene,i,
                 s[i].render,s[i].loop_us,s[i].px,s[i].flush);
            if(i%8==7)vTaskDelay(4);
        }
        fflush(stdout);
        vTaskDelay(17);
    }
}
void stop_trace(void){pfd_measuring=false;}
void sample_end(void){
    for(int i=0;i<3;i++){
        printf("PFD_DONE TSX_LIVE\n");
        fflush(stdout);
        vTaskDelay(20);
    }
}
void app_main(void){
    const gpio_num_t backlight = GPIO_NUM_2; // active low
    ESP_ERROR_CHECK(gpio_set_level(backlight, 1));
    const gpio_config_t light = {.pin_bit_mask = 1ULL << backlight, .mode = GPIO_MODE_OUTPUT};
    ESP_ERROR_CHECK(gpio_config(&light));
    const spi_bus_config_t bus = {
        .max_transfer_sz = sizeof(pixels[0]), .sclk_io_num = 3, .mosi_io_num = 5, .miso_io_num = -1,
        .quadwp_io_num = -1, .quadhd_io_num = -1,
    };
    ESP_ERROR_CHECK(spi_bus_initialize(SPI2_HOST, &bus, SPI_DMA_CH_AUTO));
    const esp_lcd_panel_io_spi_config_t spi = {
        .cs_gpio_num = GPIO_NUM_4, .dc_gpio_num = GPIO_NUM_6, .pclk_hz = 20000000,
        .trans_queue_depth = 1, .lcd_cmd_bits = 8, .lcd_param_bits = 8,
    };
    ESP_ERROR_CHECK(esp_lcd_new_panel_io_spi(SPI2_HOST, &spi, &io));
    const esp_lcd_panel_dev_config_t config = {
        .reset_gpio_num = -1, .rgb_ele_order = LCD_RGB_ELEMENT_ORDER_RGB, .bits_per_pixel = 16,
    };
    ESP_ERROR_CHECK(esp_lcd_new_panel_st7789(io, &config, &panel));
    ESP_ERROR_CHECK(esp_lcd_panel_reset(panel));
    ESP_ERROR_CHECK(esp_lcd_panel_init(panel));
    ESP_ERROR_CHECK(esp_lcd_panel_invert_color(panel, true));
    ESP_ERROR_CHECK(esp_lcd_panel_disp_on_off(panel,true));
    printf("PFD_START RGB565 240x320 SPI=20000000 rows=16 target_us=33333\n");
    pfd_start();
}
