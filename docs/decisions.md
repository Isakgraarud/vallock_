

M1

-  Version Controll
  - Switched to new naming convention. Insted of mod.rs in every module I now use a file with the same name as the module on the same file level instead.
  - id is the sha256 hash of the data. sha256 is choosen because sha1 first-collision-res is broken. (should the option for using different hashing algoritms be added?) 
  - added action do the io error for crearer error messages.

