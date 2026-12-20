

M1

-  Version Controll
  - Switched to new naming convention. Insted of mod.rs in every module I now use a file with the same name as the module on the same file level instead.
  - id is the sha256 hash of the data. sha256 is choosen because sha1 first-collision-res is broken. (should the option for using different hashing algoritms be added?) 
  - added action do the io error for crearer error messages.

  - Because memory usage is parrallell with file size. need to hold both file + compressed file in mem at ones i will use streams. 
    - streams works torugh a file at a given size and reuse the buffer. 
    
- Blob IDs use Git's SHA-256 object format.
   - Hashing streams the file in 64 KiB chunks.
